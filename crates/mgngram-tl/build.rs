//! Generates the TL types and functions from the vendored schemas.

#[allow(dead_code)]
mod schema {
    include!("src/schema.rs");
}

#[allow(dead_code)]
mod codegen {
    include!("src/codegen.rs");
}

use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let mut schemas = Vec::new();
    for name in ["main_api.tl", "auth_key.tl", "sys_msgs.tl"] {
        let path = manifest_dir.join("schema").join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        let text = std::fs::read_to_string(&path).expect("read TL schema");
        schemas.push(schema::Schema::parse(&text).expect("parse TL schema"));
    }
    println!("cargo:rerun-if-changed=src/codegen.rs");
    println!("cargo:rerun-if-changed=src/schema.rs");

    let generated = codegen::generate(&schemas);
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("out dir"));
    std::fs::write(out_dir.join("generated.rs"), generated).expect("write generated TL code");
}
