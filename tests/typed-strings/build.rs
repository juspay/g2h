fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=fixture.proto");
    g2h::BridgeGenerator::with_tonic_build()
        .with_string_enums()
        .with_string_adapter(
            "fixture.typed",
            g2h::StringAdapter::new("crate::Label", "crate::Label", "crate::Label::into_string"),
        )
        .compile_protos_with_config(Default::default(), &["fixture.proto"], &["."])?;
    Ok(())
}
