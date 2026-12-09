use std::{path::PathBuf, sync::Arc};

use ui_test::{
    Error,
    status_emitter::{StatusEmitter, Summary, TestStatus, Text},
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
pub(crate) struct WrappingStatusEmitter {
    inner: Box<dyn StatusEmitter>,
    options: Arc<EmitterOptions>,
}

impl WrappingStatusEmitter {
    pub fn new(inner: Box<dyn StatusEmitter>, options: EmitterOptions) -> Self {
        Self {
            inner,
            options: Arc::new(options),
        }
    }

    pub fn text_diff(options: EmitterOptions) -> Self {
        Self::new(Box::new(Text::diff()), options)
    }
}

impl StatusEmitter for WrappingStatusEmitter {
    fn register_test(&self, path: std::path::PathBuf) -> Box<dyn TestStatus + 'static> {
        self.inner.register_test(path)
    }

    fn finalize(
        &self,
        failed: usize,
        succeeded: usize,
        ignored: usize,
        filtered: usize,
        aborted: bool,
    ) -> Box<dyn Summary> {
        Box::new(WrappingSummary {
            inner: self.inner.finalize(failed, succeeded, ignored, filtered, aborted),
            options: self.options.clone(),
        })
    }
}

struct WrappingSummary {
    inner: Box<dyn Summary>,
    options: Arc<EmitterOptions>,
}

impl Summary for WrappingSummary {
    fn test_failure(&mut self, status: &dyn TestStatus, errors: &Vec<Error>) {
        self.inner.test_failure(status, errors);

        if let Some(path_for_actual) = &self.options.path_for_actual {
            for error in errors {
                match error {
                    Error::OutputDiffers { path, actual, .. } => {
                        // Store the actual output in the provided directory
                        // (and create it if it does not yet exist)
                        let dest = path_for_actual.join(path);
                        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
                        std::fs::write(dest, actual).unwrap();
                    }
                    _ => (),
                }
            }
        };
    }
}
