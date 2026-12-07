//! `import` and `include`: files under the root the converter was given, and
//! packages in its package directories.
//!
//! A path that starts with `/` is relative to the root, or to the package
//! the file is in, and any other path to the directory of the file it is
//! written in. No path leaves its root or its package.

use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use typst_syntax::SyntaxNode;
use typst_syntax::ast;

use super::Vm;
use crate::content::Content;
use crate::library::Native;
use crate::value::{Args, FileModule, Func, Module, Result, Value};
use crate::{Error, MAX_DEPTH, MAX_IMPORT_LEN};

/// Resolves a path written in a file in `directory`. Both are relative to
/// the root, and so is the result.
fn resolve(directory: &Path, path: &str) -> Result<PathBuf> {
    let outside = || Error::new(format!("the path \"{path}\" is outside of the root"));
    let mut resolved = match path.strip_prefix('/') {
        Some(_) => PathBuf::new(),
        None => directory.to_path_buf(),
    };
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if !resolved.pop() {
                    return Err(outside());
                }
            }
            // A part that the system reads as more than a name, such as a
            // drive, could point anywhere.
            name => match Path::new(name).components().collect::<Vec<_>>()[..] {
                [Component::Normal(_)] => resolved.push(name),
                _ => return Err(outside()),
            },
        }
    }
    Ok(resolved)
}

/// A file being evaluated: the directory its paths start from, its path
/// in there, and the package it belongs to, if any.
#[derive(Clone, PartialEq)]
pub(super) struct SourceFile {
    base: PathBuf,
    path: PathBuf,
    package: Option<String>,
}

impl SourceFile {
    /// How errors name the file.
    fn name(&self) -> String {
        match &self.package {
            Some(spec) => format!("{spec}/{}", self.path.display()),
            None => self.path.display().to_string(),
        }
    }
}

/// Puts the name of the file in front of an error from inside it.
fn within(file: &SourceFile, error: Error) -> Error {
    Error::new(format!("in \"{}\": {error}", file.name()))
}

/// `@namespace/name:version`, split and checked.
fn parse_spec(spec: &str) -> Result<(&str, &str, &str)> {
    let invalid = |why: &str| Error::new(format!("invalid package specification `{spec}`: {why}"));
    let rest = spec
        .strip_prefix('@')
        .ok_or_else(|| invalid("it must start with `@`"))?;
    let (namespace, rest) = rest
        .split_once('/')
        .ok_or_else(|| invalid("it has no name"))?;
    let (name, version) = rest
        .split_once(':')
        .ok_or_else(|| invalid("it has no version"))?;
    let identifier = |part: &str| typst_syntax::is_ident(part);
    if !identifier(namespace) || !identifier(name) {
        return Err(invalid("the namespace and the name must be identifiers"));
    }
    let numbers: Vec<&str> = version.split('.').collect();
    if numbers.len() != 3 || numbers.iter().any(|n| n.parse::<u32>().is_err()) {
        return Err(invalid("the version must be major.minor.patch"));
    }
    Ok((namespace, name, version))
}

/// The value of a key in a table of a TOML manifest, for the plain strings
/// that `typst.toml` holds.
fn manifest_value(manifest: &str, table: &str, key: &str) -> Option<String> {
    let mut current = "";
    for line in manifest.lines() {
        let line = line.trim();
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            current = header.trim();
            continue;
        }
        if current != table {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if name.trim() == key {
            let value = value.trim();
            let value = value
                .split_once(" #")
                .map_or(value, |(value, _)| value)
                .trim();
            return value
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
                .map(|value| value.replace("\\\"", "\"").replace("\\\\", "\\"));
        }
    }
    None
}

impl Vm {
    /// The entrypoint of a package, from the first package directory that
    /// has it.
    fn package(&self, spec: &str) -> Result<SourceFile> {
        let (namespace, name, version) = parse_spec(spec)?;
        if self.packages.is_empty() {
            return Err(Error::new(format!(
                "cannot import the package `{spec}`: the converter was given no package directories"
            )));
        }
        let base = self
            .packages
            .iter()
            .map(|directory| directory.join(namespace).join(name).join(version))
            .find(|directory| directory.join("typst.toml").is_file())
            .ok_or_else(|| {
                Error::new(format!(
                    "package `{spec}` was not found in the package directories"
                ))
            })?;
        let manifest = std::fs::read_to_string(base.join("typst.toml")).map_err(|error| {
            Error::new(format!("cannot read the manifest of `{spec}`: {error}"))
        })?;
        let field = |key: &str| manifest_value(&manifest, "package", key);
        if field("name").as_deref() != Some(name) || field("version").as_deref() != Some(version) {
            return Err(Error::new(format!(
                "the manifest of `{spec}` names another package or version"
            )));
        }
        let entrypoint = field("entrypoint")
            .ok_or_else(|| Error::new(format!("the manifest of `{spec}` has no entrypoint")))?;
        Ok(SourceFile {
            path: resolve(Path::new(""), &entrypoint)?,
            package: Some(spec.to_string()),
            base,
        })
    }

    /// The file a path names, from the file it is written in.
    fn locate(&self, path: &str) -> Result<SourceFile> {
        if path.starts_with('@') {
            return self.package(path);
        }
        let (base, directory, package) = match self.files.last() {
            Some(file) => (
                file.base.clone(),
                file.path.parent().unwrap_or(Path::new("")).to_path_buf(),
                file.package.clone(),
            ),
            None => {
                let root = self.root.clone().ok_or_else(|| {
                    Error::new(format!(
                        "cannot read \"{path}\": the converter was given no root"
                    ))
                })?;
                (root, PathBuf::new(), None)
            }
        };
        Ok(SourceFile {
            path: resolve(&directory, path)?,
            package,
            base,
        })
    }

    /// Reads and parses the file a path names.
    fn load(&mut self, path: &str) -> Result<(SourceFile, SyntaxNode)> {
        let file = self.locate(path)?;
        if self.files.contains(&file) {
            return Err(Error::new(format!("cyclic import of \"{}\"", file.name())));
        }
        let text = std::fs::read_to_string(file.base.join(&file.path))
            .map_err(|error| Error::new(format!("cannot read \"{}\": {error}", file.name())))?;
        if text.len() > MAX_IMPORT_LEN {
            return Err(within(
                &file,
                Error::new(format!("the file is longer than {MAX_IMPORT_LEN} bytes")),
            ));
        }
        let node = typst_syntax::parse(&text);
        if let Some(error) = node.errors_and_warnings().0.into_iter().next() {
            return Err(within(&file, Error::new(error.message.to_string())));
        }
        if crate::depth(&node) > MAX_DEPTH {
            return Err(within(&file, crate::too_deep()));
        }
        Ok((file, node))
    }

    /// `eval(source, mode: "code", scope: (:))`: evaluates a string with
    /// only the standard library and the given scope in view, as Typst does.
    pub(super) fn eval_string(&mut self, mut args: Args) -> Result<Value> {
        let source = match args.expect_value("source")? {
            Value::Str(source) => source,
            other => {
                return Err(Error::new(format!(
                    "expected string, found {}",
                    other.kind()
                )));
            }
        };
        let mode = match args.named("mode") {
            None => "code".to_string(),
            Some(Value::Str(mode)) if matches!(mode.as_str(), "code" | "markup" | "math") => mode,
            Some(_) => return Err(Error::new("expected \"markup\", \"math\" or \"code\"")),
        };
        let scope = match args.named("scope") {
            None => Vec::new(),
            Some(Value::Dict(pairs)) => pairs,
            Some(other) => {
                return Err(Error::new(format!(
                    "expected dictionary, found {}",
                    other.kind()
                )));
            }
        };
        args.finish()?;
        // Parsing is recursive, and the stack was sized for this much.
        self.eval_left = self.eval_left.checked_sub(source.len()).ok_or_else(|| {
            Error::unsupported(format!(
                "eval of more than {} bytes in one equation",
                crate::EVAL_LEN
            ))
        })?;
        let root = match mode.as_str() {
            "code" => typst_syntax::parse_code(&source),
            "markup" => typst_syntax::parse(&source),
            _ => typst_syntax::parse_math(&source),
        };
        if let Some(error) = root.errors_and_warnings().0.into_iter().next() {
            return Err(Error::new(error.message.to_string()));
        }

        let outer_scopes = std::mem::replace(&mut self.scopes, vec![scope]);
        let outer_captured = std::mem::replace(&mut self.captured, 0);
        let outer_flow = self.flow.take();
        let result = self.deeper(|vm| match mode.as_str() {
            "code" => {
                let code = root
                    .cast::<ast::Code>()
                    .ok_or_else(|| Error::new("expected code"))?;
                vm.eval_block(code.exprs())
            }
            "markup" => {
                let markup = root
                    .cast::<ast::Markup>()
                    .ok_or_else(|| Error::new("expected markup"))?;
                vm.eval_markup(markup).map(Value::Content)
            }
            _ => {
                let math = root
                    .cast::<ast::Math>()
                    .ok_or_else(|| Error::new("expected math"))?;
                vm.eval_math(math).map(Value::Content)
            }
        });
        self.scopes = outer_scopes;
        self.captured = outer_captured;
        self.flow = outer_flow;
        result
    }

    /// `json(path)`, `csv(path, delimiter: ",", row-type: array)` and
    /// `read(path)`: a data file, found as `import` finds files.
    pub(super) fn load_data(&mut self, native: Native, mut args: Args) -> Result<Value> {
        let path = match args.expect_value("source")? {
            Value::Str(path) => path,
            other => {
                return Err(Error::unsupported(format!(
                    "reading data from {}",
                    other.kind()
                )));
            }
        };
        let delimiter = match args.named("delimiter") {
            None => ',',
            Some(Value::Str(text)) => {
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if c.is_ascii() => c,
                    (Some(_), None) => {
                        return Err(Error::new("delimiter must be an ASCII character"));
                    }
                    _ => return Err(Error::new("delimiter must be a single character")),
                }
            }
            Some(other) => {
                return Err(Error::new(format!(
                    "expected string, found {}",
                    other.kind()
                )));
            }
        };
        let dictionaries = match args.named("row-type") {
            None => false,
            Some(Value::Func(Func::Native(Native::Type("dictionary")))) => true,
            Some(Value::Func(Func::Native(Native::Type("array")))) => false,
            Some(_) => return Err(Error::new("expected `array` or `dictionary`")),
        };
        if matches!(native, Native::Read) {
            match args.named("encoding") {
                None | Some(Value::Str(_)) => {}
                Some(Value::None) => return Err(Error::unsupported("reading bytes")),
                Some(other) => {
                    return Err(Error::new(format!(
                        "expected string or none, found {}",
                        other.kind()
                    )));
                }
            }
        }
        args.finish()?;
        let file = self.locate(&path)?;
        let text = std::fs::read_to_string(file.base.join(&file.path))
            .map_err(|error| Error::new(format!("cannot read \"{}\": {error}", file.name())))?;
        if text.len() > MAX_IMPORT_LEN {
            return Err(within(
                &file,
                Error::new(format!("the file is longer than {MAX_IMPORT_LEN} bytes")),
            ));
        }
        let within = |error| within(&file, error);
        Ok(match native {
            Native::Json => crate::data::json(&text).map_err(within)?,
            Native::Csv => {
                let rows = crate::data::csv(&text, delimiter).map_err(within)?;
                let mut rows = rows.into_iter();
                if dictionaries {
                    let header = rows.next().unwrap_or_default();
                    Value::Array(
                        rows.map(|row| {
                            Value::Dict(
                                header
                                    .iter()
                                    .cloned()
                                    .zip(row.into_iter().map(Value::Str))
                                    .collect(),
                            )
                        })
                        .collect(),
                    )
                } else {
                    Value::Array(
                        rows.map(|row| Value::Array(row.into_iter().map(Value::Str).collect()))
                            .collect(),
                    )
                }
            }
            _ => Value::Str(text),
        })
    }

    /// Evaluates a file with variables of its own, as Typst does: it sees
    /// nothing of the file that asked for it.
    fn in_file<T>(
        &mut self,
        path: &str,
        evaluate: impl FnOnce(&mut Self, ast::Markup) -> Result<T>,
    ) -> Result<(T, Vec<(String, Value)>)> {
        let (file, node) = self.load(path)?;
        let markup = node
            .cast::<ast::Markup>()
            .ok_or_else(|| within(&file, Error::new("the file is not markup")))?;

        let outer_scopes = std::mem::replace(&mut self.scopes, vec![Vec::new()]);
        let outer_captured = std::mem::replace(&mut self.captured, 0);
        let outer_flow = self.flow.take();
        self.files.push(file);

        let result = self.deeper(|vm| evaluate(vm, markup));

        let file = self.files.pop().expect("the file was pushed above");
        let scopes = std::mem::replace(&mut self.scopes, outer_scopes);
        self.captured = outer_captured;
        self.flow = outer_flow;

        let definitions = scopes.into_iter().next().unwrap_or_default();
        result
            .map(|value| (value, definitions))
            .map_err(|error| within(&file, error))
    }

    /// The definitions of what an `import` names: a file or a module.
    fn module(&mut self, source: ast::Expr) -> Result<Module> {
        match self.eval(source)? {
            Value::Str(path) => {
                // The rules of the file stay in the file.
                let (content, definitions) =
                    self.in_file(&path, |vm, markup| vm.eval_markup(markup))?;
                Ok(Module::File(Rc::new(FileModule {
                    definitions,
                    content,
                })))
            }
            Value::Module(module) => Ok(module),
            other => Err(Error::new(format!(
                "expected path or module, found {}",
                other.kind()
            ))),
        }
    }

    /// Evaluates `import "file.typ"`, with `as name`, `: a, b` or `: *`.
    pub(super) fn eval_import(&mut self, import: ast::ModuleImport) -> Result<()> {
        let module = self.module(import.source())?;
        let new_name = import.new_name();
        if let Some(name) = new_name {
            self.define(name.as_str(), Value::Module(module.clone()));
        }

        match import.imports() {
            None if new_name.is_none() => {
                let name = import.bare_name().map_err(|_| {
                    Error::new("cannot name this import: add `as name` or name what to import")
                })?;
                self.define(&name, Value::Module(module));
            }
            None => {}
            Some(ast::Imports::Wildcard) => match module {
                Module::File(file) => {
                    for (name, value) in file.definitions.iter() {
                        self.define(name, value.clone());
                    }
                }
                _ => {
                    return Err(Error::unsupported(
                        "importing everything from a built-in module",
                    ));
                }
            },
            Some(ast::Imports::Items(items)) => {
                for item in items.iter() {
                    let mut value = Value::Module(module.clone());
                    for part in item.path().iter() {
                        value = self.field(value, part.as_str())?;
                    }
                    self.define(item.bound_name().as_str(), value);
                }
            }
        }
        Ok(())
    }

    /// Evaluates `include "file.typ"` into what the file shows.
    pub(super) fn eval_include(&mut self, include: ast::ModuleInclude) -> Result<Content> {
        match self.eval(include.source())? {
            Value::Str(path) => {
                let (content, _) = self.in_file(&path, |vm, markup| vm.eval_markup(markup))?;
                Ok(content)
            }
            other => Err(Error::new(format!("expected path, found {}", other.kind()))),
        }
    }
}
