//! Status emitter as used by CGA.
//!
//! Mostly copied from `ui_test::status_emitter::Text`, as we can not adapt that implementation externally to suit our needs.
//!
//! Specifically never print the diff or file output as that is rarely helpful. (too long & too much RAM)

use std::{
    borrow::Cow,
    fmt::{Debug, Display},
    path::{Path, PathBuf},
    sync::Arc,
};

use annotate_snippets::{Renderer, Snippet};
use ui_test::{
    Error, Pattern,
    color_eyre::owo_colors::OwoColorize as _,
    diagnostics::{Level, Message},
    spanned::Span,
    status_emitter::{RevisionStyle, StatusEmitter, Summary, TestStatus},
};

use crate::compile_test::TestContext;

pub(crate) struct EmitterOptions {
    path_for_actual: Option<PathBuf>,
}

impl From<&TestContext> for EmitterOptions {
    fn from(value: &TestContext) -> Self {
        Self {
            path_for_actual: value.path_for_actual.clone(),
        }
    }
}

/// A [StatusEmitter] wrapper that operates as the inner [StatusEmitter], with optional extra behaviour.
pub(crate) struct CgaEmitter {
    options: Arc<EmitterOptions>,
}

impl CgaEmitter {
    pub fn new(options: EmitterOptions) -> Self {
        Self {
            options: Arc::new(options),
        }
    }
}

impl StatusEmitter for CgaEmitter {
    fn register_test(&self, path: PathBuf) -> Box<dyn TestStatus> {
        Box::new(PathAndRev {
            path,
            revision: String::new(),
        })
    }

    fn finalize(
        &self,
        _failed: usize,
        succeeded: usize,
        ignored: usize,
        filtered: usize,
        aborted: bool,
    ) -> Box<dyn Summary> {
        Box::new(CgaSummary {
            failures: vec![],
            succeeded,
            ignored,
            filtered,
            aborted,
            options: self.options.clone(),
        })
    }
}

struct CgaSummary {
    failures: Vec<String>,
    succeeded: usize,
    ignored: usize,
    filtered: usize,
    aborted: bool,

    options: Arc<EmitterOptions>,
}

impl Summary for CgaSummary {
    fn test_failure(&mut self, status: &dyn TestStatus, errors: &Vec<Error>) {
        let revision = if status.revision().is_empty() {
            "".to_string()
        } else {
            format!(" (revision: {})", status.revision())
        };
        for error in errors {
            print_error(error, status.path());
        }
        self.failures.push(format!("{}{revision}", display(status.path())));

        if let Some(path_for_actual) = &self.options.path_for_actual {
            for error in errors {
                if let Error::OutputDiffers { path, actual, .. } = error {
                    // Store the actual output in the provided directory
                    // (and create it if it does not yet exist)
                    let dest = path_for_actual.join(path);
                    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
                    std::fs::write(dest, actual).unwrap();
                }
            }
        };
    }
}

#[derive(Clone)]
struct PathAndRev {
    path: PathBuf,
    revision: String,
}

impl TestStatus for PathAndRev {
    fn path(&self) -> &Path {
        &self.path
    }

    fn for_revision(&self, revision: &str, _style: RevisionStyle) -> Box<dyn TestStatus> {
        Box::new(Self {
            path: self.path.clone(),
            revision: revision.to_owned(),
        })
    }

    fn for_path(&self, path: &Path) -> Box<dyn TestStatus> {
        Box::new(Self {
            path: path.to_path_buf(),
            revision: self.revision.clone(),
        })
    }

    fn failed_test(&self, _cmd: &str, _stderr: &[u8], _stdout: &[u8]) -> Box<dyn Debug> {
        Box::new(())
    }

    fn revision(&self) -> &str {
        &self.revision
    }
}

impl Drop for CgaSummary {
    fn drop(&mut self) {
        if self.failures.is_empty() {
            println!();
            if self.aborted {
                print!("test result: cancelled.");
            } else {
                print!("test result: {}.", "ok".green());
            }
        } else {
            println!("{}", "FAILURES:".bright_red().underline().bold());
            for line in &self.failures {
                println!("{line}");
            }
            println!();
            print!("test result: {}.", "FAIL".bright_red());
            print!(" {} failed", self.failures.len().to_string().green());
            if self.succeeded > 0 || self.ignored > 0 || self.filtered > 0 {
                print!(";");
            }
        }
        if self.succeeded > 0 {
            print!(" {} passed", self.succeeded.to_string().green());
            if self.ignored > 0 || self.filtered > 0 {
                print!(";");
            }
        }
        if self.ignored > 0 {
            print!(" {} ignored", self.ignored.to_string().yellow());
            if self.filtered > 0 {
                print!(";");
            }
        }
        if self.filtered > 0 {
            print!(" {} filtered out", self.filtered.to_string().yellow());
        }
        println!();
        println!();
    }
}

fn print_error(error: &Error, path: &Path) {
    /// Every error starts with a header like that, to make them all easy to find.
    /// It is made to look like the headers printed for spanned errors.
    fn print_error_header(msg: impl Display) {
        let text = format!("{} {msg}", "error:".bright_red());
        println!("{}", text.bold());
    }

    match error {
        Error::ExitStatus {
            status,
            expected,
            reason,
        } => {
            // `status` prints as `exit status: N`.
            create_error(
                format!("test got {status}, but expected {expected}"),
                &[&[(reason, reason.span.clone())]],
                path,
            )
        }
        Error::Command { kind, status } => {
            // `status` prints as `exit status: N`.
            print_error_header(format_args!("{kind} failed with {status}"));
        }
        Error::PatternNotFound { pattern, expected_line } => {
            let line = match expected_line {
                Some(line) => format!("on line {line}"),
                None => "outside the testfile".to_string(),
            };
            let msg = match &**pattern {
                Pattern::SubString(s) => {
                    format!("`{s}` not found in diagnostics {line}")
                }
                Pattern::Regex(r) => {
                    format!("`/{r}/` does not match diagnostics {line}")
                }
            };
            // This will print a suitable error header.
            create_error(msg, &[&[("expected because of this pattern", pattern.span())]], path);
        }
        Error::CodeNotFound { code, expected_line } => {
            let line: Cow<'_, _> = match expected_line {
                Some(line) => format!("on line {line}").into(),
                None => "outside the testfile".into(),
            };
            create_error(
                format!("diagnostic code `{}` not found {line}", **code),
                &[&[("expected because of this pattern", code.span())]],
                path,
            );
        }
        Error::NoPatternsFound => {
            print_error_header("expected error patterns, but found none");
            println!("If this is expected, consider annotating the file with `//@check-pass`");
        }
        Error::PatternFoundInPassTest { mode, span } => {
            let annot = [("expected because of this annotation", span.clone())];
            let mut lines: Vec<&[_]> = vec![&annot];
            let annot = [("expected because of this mode change", mode.clone())];
            if !mode.is_dummy() {
                lines.push(&annot)
            }
            // This will print a suitable error header.
            create_error("error pattern found in pass test", &lines, path);
        }
        Error::OutputDiffers {
            path: output_path,
            actual,
            output,
            expected,
            bless_command,
        } => {
            let bless = || {
                if let Some(bless_command) = bless_command {
                    println!(
                        "Execute `{}` to update `{}` to the actual output\n\tor set CGA_PATH_FOR_ACTUAL_STR=/path to write the output files to a directory",
                        bless_command,
                        display(output_path)
                    );
                }
            };
            if expected.is_empty() {
                print_error_header("no output was expected");
                bless();
                println!(
                    "{}",
                    format!("+++ <{} output>", output_path.extension().unwrap().to_str().unwrap()).green()
                );
                println!("Output has been disabled");
            } else if output.is_empty() {
                print_error_header("no output was emitted");
                if let Some(bless_command) = bless_command {
                    println!("Execute `{}` to remove `{}`", bless_command, display(output_path));
                }
            } else {
                print_error_header("actual output differed from expected");
                bless();
                println!(
                    "{}",
                    format!("--- {} [len:{}]", display(output_path), expected.len()).red()
                );
                println!(
                    "{} (diff printing has been disabled)", // Do not compute diffs for CGA as they can be too large.
                    format!(
                        "+++ <{} output [len:{}]>",
                        output_path.extension().unwrap().to_str().unwrap(),
                        actual.len()
                    )
                    .green()
                );
            }
        }
        Error::ErrorsWithoutPattern { path, msgs } => {
            if let Some((path, _)) = path.as_ref() {
                let msgs = msgs
                    .iter()
                    .map(|msg| {
                        let text = match (&msg.code, msg.level) {
                            (Some(code), Level::Error) => {
                                format!("Error[{code}]: {}", msg.message)
                            }
                            _ => format!("{:?}: {}", msg.level, msg.message),
                        };
                        (text, msg.span.clone().unwrap_or_default())
                    })
                    .collect::<Vec<_>>();
                // This will print a suitable error header.

                let error_msg: Cow<'_, str> = match msgs.len() {
                    1 => "there was 1 unmatched diagnostic".into(),
                    n => format!("there were {n} unmatched diagnostics").into(),
                };
                create_error(
                    error_msg,
                    &[&msgs
                        .iter()
                        .map(|(msg, lc)| (msg.as_ref(), lc.clone()))
                        .collect::<Vec<_>>()],
                    path,
                );
            } else {
                let error_msg: Cow<'_, str> = match msgs.len() {
                    1 => {
                        "there was 1 unmatched diagnostic that occurred outside the testfile and had no pattern".into()
                    }
                    n => format!(
                        "there were {n} unmatched diagnostics that occurred outside the testfile and had no pattern"
                    )
                    .into(),
                };
                print_error_header(error_msg);
                for Message {
                    level,
                    message,
                    line: _,
                    code: _,
                    span: _,
                } in msgs
                {
                    println!("    {level:?}: {message}")
                }
            }
        }
        Error::InvalidComment { msg, span } => {
            // This will print a suitable error header.
            create_error(msg, &[&[("", span.clone())]], path)
        }
        Error::MultipleRevisionsWithResults { kind, lines } => {
            let title = format!("multiple {kind} found");
            // This will print a suitable error header.
            create_error(title, &lines.iter().map(|_line| &[] as &[_]).collect::<Vec<_>>(), path)
        }
        Error::Bug(msg) => {
            print_error_header("a bug in `ui_test` occurred");
            println!("{msg}");
        }
        Error::Aux { path: aux_path, errors } => {
            create_error(
                "aux build failed",
                &[&[(&display(path), aux_path.span.clone())]],
                &aux_path.span.file,
            );
            for error in errors {
                print_error(error, aux_path);
            }
        }
        Error::Rustfix(error) => {
            print_error_header(format_args!(
                "failed to apply suggestions for {} with rustfix",
                display(path)
            ));
            println!("{error}");
            println!("Add //@no-rustfix to the test file to ignore rustfix suggestions");
        }
        Error::ConfigError(msg) => println!("{msg}"),
    }
    println!();
}

#[allow(clippy::type_complexity)]
fn create_error(s: impl AsRef<str>, lines: &[&[(&str, Span)]], file: &Path) {
    let source = std::fs::read_to_string(file).unwrap();
    let file = display(file);
    let mut msg = annotate_snippets::Level::Error.title(s.as_ref());
    for &label in lines {
        let annotations = label
            .iter()
            .filter(|(_, span)| !span.is_dummy())
            .map(|(label, span)| annotate_snippets::Level::Error.span(span.bytes.clone()).label(label))
            .collect::<Vec<_>>();
        if !annotations.is_empty() {
            let snippet = Snippet::source(&source)
                .fold(true)
                .origin(&file)
                .annotations(annotations);
            msg = msg.snippet(snippet);
        }
        let footer = label
            .iter()
            .filter(|(_, span)| span.is_dummy())
            .map(|(label, _)| annotate_snippets::Level::Note.title(label));
        msg = msg.footers(footer);
    }
    let renderer = if colored::control::SHOULD_COLORIZE.should_colorize() {
        Renderer::styled()
    } else {
        Renderer::plain()
    };
    println!("{}", renderer.render(msg));
}

fn display(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}
