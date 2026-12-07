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
use crate::value::{FileModule, Module, Result, Value};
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
