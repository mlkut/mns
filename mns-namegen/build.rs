fn main() {
    // The vendored HashWX native JIT/interpreter is not wired up for wasm32;
    // name generation returns GenerateError::HashWx there instead of building
    // C code or calling hashwx_exec on the unsupported wasm compiler path.
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        return;
    }

    let root = "vendor/hashwx";
    println!("cargo:rerun-if-changed={root}");
    let mut build = cc::Build::new();
    build
        .include(format!("{root}/include"))
        .define("HASHWX_STATIC", None)
        .std("c11");
    for source in [
        "compiler",
        "compiler_a64",
        "compiler_wasm",
        "compiler_x86",
        "context",
        "hashwx",
        "program",
        "program_exec",
        "siphash_rng",
        "virtual_memory",
    ] {
        build.file(format!("{root}/src/{source}.c"));
    }
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        build.define("NDEBUG", None);
    }
    build.compile("hashwx");
}
