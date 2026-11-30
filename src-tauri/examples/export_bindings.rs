fn main() -> Result<(), Box<dyn std::error::Error>> {
    mikasa_app::export_bindings()?;
    Ok(())
}
