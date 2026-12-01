//! Assertions on the callgraph exported by the CGA driver.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use cga_data::callgraph::{Callgraph, EdgeKind, NodeId};
use cga_data::cmd::DriverInput;

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "cga-graph-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).expect("Failed to create graph test directory");
        Self(path)
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("Failed to remove graph test directory");
    }
}

fn extract(fixture: &str, flags: &[&str]) -> Callgraph {
    let directory = TestDirectory::new();
    let source = Path::new(file!()).parent().unwrap().join("graph").join(fixture);
    let input = DriverInput {
        lint: None,
        extract: true,
    };
    let output = Command::new(env!("CARGO_BIN_EXE_cga-driver"))
        .arg(&source)
        .args([
            "--edition=2024",
            "--crate-name=graph_case",
            "--emit=metadata",
            "-Zalways-encode-mir",
            "-Zhint-mostly-unused",
        ])
        .args(flags)
        .arg("--out-dir")
        .arg(&directory.0)
        .env("CGA_INPUT", serde_json::to_string(&input).unwrap())
        .env("RUSTC_ICE", "0")
        .env_remove("RUSTC_LOG")
        .output()
        .expect("Failed to execute CGA driver");
    assert!(
        output.status.success(),
        "Extraction failed for {}:\n{}",
        source.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    let file = std::fs::File::open(directory.0.join("graph_case.callgraph.json"))
        .expect("CGA did not produce the requested callgraph");
    serde_json::from_reader(file).expect("CGA produced an invalid callgraph")
}

fn node_name(graph: &Callgraph, id: NodeId) -> &str {
    let index: u32 = id.into();
    &graph.nodes[index as usize].name
}

#[test]
fn empty_binary_has_no_startup_only_graph_components() {
    let graph = extract("startup.rs", &[]);
    let roots: Vec<_> = graph.roots.iter().map(|&id| node_name(&graph, id)).collect();
    assert_eq!(roots, ["graph_case::main"]);
    assert_eq!(graph.nodes.len(), 1, "Unexpected startup-only nodes: {graph:#?}");
    assert!(graph.edges.is_empty(), "Unexpected startup-only edges: {graph:#?}");
}

#[test]
fn intrinsics_skip_backend_bodies_and_keep_real_fallbacks() {
    let graph = extract("intrinsics.rs", &[]);
    // `black_box` must be overridden, and the LLVM backend replaces `sqrtf16`.
    for intrinsic in ["::intrinsics::black_box", "::intrinsics::sqrtf16"] {
        assert!(graph.nodes.iter().any(|node| node.name.contains(intrinsic)));
        assert!(
            !graph
                .edges
                .iter()
                .any(|(&from, edges)| node_name(&graph, from).contains(intrinsic) && !edges.is_empty()),
            "Backend intrinsic fallback was traversed: {intrinsic}"
        );
    }
    // The LLVM backend uses the fallback body of `rotate_left`.
    assert!(
        graph.edges.iter().any(|(&from, edges)| {
            node_name(&graph, from).contains("::intrinsics::rotate_left")
                && edges.iter().any(|edge| {
                    matches!(
                        edge.kind,
                        EdgeKind::Called(to)
                            if node_name(&graph, to).contains("::intrinsics::unchecked_funnel_shl")
                    )
                })
        }),
        "Executed rotation fallback was lost: {graph:#?}"
    );
}

#[test]
fn fn_items_held_in_locals_are_followed() {
    // Without MIR optimizations, function items stay in locals instead of becoming constants.
    let graph = extract("fn_item_locals.rs", &["-Zmir-opt-level=0"]);
    let main_edges: Vec<_> = graph
        .edges
        .iter()
        .filter(|&(&from, _)| node_name(&graph, from) == "graph_case::main")
        .flat_map(|(_, edges)| edges)
        .collect();
    assert!(
        main_edges
            .iter()
            .any(|edge| matches!(edge.kind, EdgeKind::Called(to) if node_name(&graph, to) == "graph_case::called")),
        "Call through a local was lost: {graph:#?}"
    );
    assert!(
        main_edges
            .iter()
            .any(|edge| matches!(edge.kind, EdgeKind::FnPtrCast(to) if node_name(&graph, to) == "graph_case::cast")),
        "Cast of a local to a function pointer was lost: {graph:#?}"
    );
}

#[test]
fn no_empty_drop_glue() {
    // No empty drop glue shims should end up in the callgraph.
    let graph = extract("drop_glue.rs", &[]);

    assert!(
        !graph
            .edges
            .iter()
            .flat_map(|(_, edges)| edges)
            .filter_map(|edge| edge.kind.opt_node_id())
            .any(|to| node_name(&graph, to).contains("- shim(None)")),
        "Callgraph still contains empty shims: {graph:#?}"
    );
}
