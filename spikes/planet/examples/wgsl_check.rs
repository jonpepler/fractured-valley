fn main() {
    let src = planet::gpu::shader_source(&planet::Planet::new(planet::Params::new(7)).f);
    std::fs::write(std::env::temp_dir().join("planet_full.wgsl"), &src).unwrap();
    match naga::front::wgsl::parse_str(&src) {
        Ok(m) => {
            let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
            match v.validate(&m) { Ok(_) => println!("ok"), Err(e) => println!("{}", e.emit_to_string(&src)) }
        }
        Err(e) => println!("{}", e.emit_to_string(&src)),
    }
}
