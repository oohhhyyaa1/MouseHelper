//! Prints the mice MouseHelper can see: `cargo run --example list_mice`
fn main() {
    #[cfg(windows)]
    {
        use mousehelper::win;
        println!("All mouse devices:");
        for d in win::list_mice() {
            let kind = match d.ids {
                Some(id) => format!("external {id}"),
                None => "built-in (touchpad)".to_string(),
            };
            println!("  {kind:<22} {}", d.path);
        }
        println!("External mice (what the settings page shows):");
        for (id, name) in win::external_mice() {
            println!("  {name}  {id}");
        }
    }
}
