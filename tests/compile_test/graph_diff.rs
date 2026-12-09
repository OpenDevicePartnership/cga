//! Module to compare the generated Graphciz graph when running `cargo cga test` with the stored copy in the repository.

use bstr::ByteSlice;
use ui_test::{Error, Errored, build_manager::BuildManager, custom_flags::Flag, per_test_config::TestConfig};

use crate::compile_test::test_to_output_path;

#[derive(Clone, Debug)]
pub(crate) struct GraphDiff {
    /// Whether to update the reference file when the output differs.
    pub bless: bool,
}

impl Flag for GraphDiff {
    fn clone_inner(&self) -> Box<dyn Flag> {
        Box::new(self.clone())
    }

    fn must_be_unique(&self) -> bool {
        true
    }

    fn post_test_action(
        &self,
        config: &TestConfig,
        output: &std::process::Output,
        _build_manager: &BuildManager,
    ) -> Result<(), ui_test::Errored> {
        let test_path = config.status.path(); // 'Cargo.toml' or 'async.rs'.
        let per_test_output_path = &config.config.out_dir; // This `out_dir` has been adapted somewhere in `ui_test` just for this test.

        let actual_path = test_to_output_path(per_test_output_path, test_path, "callgraph");
        let reference_path = test_path.with_extension(config.extension("callgraph"));

        // Note: do not assume the actual or reference file exists.
        let actual: Vec<u8> = std::fs::read(&actual_path).unwrap_or_default();
        let reference = std::fs::read(&reference_path).unwrap_or_default();

        // Normalize both files (reference too, as carriage returns might be mixed up in there)
        let actual_normalized = normalize(config, actual.clone());
        let reference_normalized = normalize(config, reference.clone());

        if actual_normalized == reference_normalized {
            return Ok(());
        }

        if self.bless {
            if actual_normalized.is_empty() {
                let _ = std::fs::remove_file(&reference_path);
            } else {
                std::fs::write(&reference_path, &actual_normalized).unwrap();
            }
            return Ok(());
        }

        Err(Errored {
            command: format!("`cargo cga test` of {}", test_path.display()),
            errors: vec![Error::OutputDiffers {
                path: reference_path,
                actual: actual_normalized,
                output: actual,
                expected: reference_normalized,
                bless_command: config.config.bless_command.clone(),
            }],
            stderr: output.stderr.clone(),
            stdout: output.stdout.clone(),
        })
    }
}

fn normalize(_config: &TestConfig, text: Vec<u8>) -> Vec<u8> {
    // Graph backslash pattern as used for Windows.
    let text = text.replace("\\\\", "/");

    // Remove carriage returns when running tests on Windows. (as in ui_test::Config)
    #[cfg(windows)]
    let text = text.replace(b"\r", b"");

    text
}
