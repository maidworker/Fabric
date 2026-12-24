// custom compiler - trademarked by wudk

use crate::ast::{self, Module};
use crate::bytecode::Program;
use crate::diag::Diagnostics;
use crate::lower::lower;
use crate::parser::parse_module;
use crate::sema::{analyze, Analysis};
use crate::span::{SourceMap, Span};
use crate::verify::{verify, Linked, VerifyReport};

pub struct Source {
    pub name: String,
    pub text: String,
}

impl Source {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: text.into(),
        }
    }
}

pub struct Build {
    pub diags: Diagnostics,
    pub ast: ast::Program,
    pub analysis: Option<Analysis>,
    pub program: Option<Program>,
    pub report: Option<VerifyReport>,
}

impl Build {
    pub fn ok(&self) -> bool {
        self.program.is_some()
    }
}

pub fn parse_sources(map: &mut SourceMap, sources: Vec<Source>, diags: &mut Diagnostics) -> Vec<Module> {
    let mut modules = Vec::new();
    for source in sources {
        let text = source.text.trim_start_matches('\u{feff}').to_string();
        let id = map.add(source.name.clone(), text.clone());
        modules.push(parse_module(id, &source.name, &text, diags));
    }
    modules
}

pub fn compile(
    map: &mut SourceMap,
    sources: Vec<Source>,
    prelude: Option<&Analysis>,
    linked: &Linked,
) -> Build {
    let mut diags = Diagnostics::new();
    let modules = parse_sources(map, sources, &mut diags);
    let ast = ast::Program { modules };

    if diags.has_errors() {
        diags.sort();
        return Build {
            diags,
            ast,
            analysis: None,
            program: None,
            report: None,
        };
    }

    let analysis = analyze(&ast.modules, prelude, &mut diags);
    if diags.has_errors() {
        diags.sort();
        return Build {
            diags,
            ast,
            analysis: Some(analysis),
            program: None,
            report: None,
        };
    }

    let program = lower(&ast.modules, &analysis);
    match verify(&program, linked) {
        Ok(report) => {
            diags.sort();
            Build {
                diags,
                ast,
                analysis: Some(analysis),
                program: Some(program),
                report: Some(report),
            }
        }
        Err(errors) => {
            for error in errors {
                diags.error("V0000", Span::default(), format!("internal compiler error: {error}"));
            }
            Build {
                diags,
                ast,
                analysis: Some(analysis),
                program: None,
                report: None,
            }
        }
    }
}
