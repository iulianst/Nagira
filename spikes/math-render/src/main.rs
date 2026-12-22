//! Spike 3: measures `RaTeX` over the math corpus in `corpus.txt`. Build with the `ratex` feature
//! (the default) to measure it, or with `--no-default-features` for the baseline binary size.
//! With the `png` feature, `--png <dir>` writes one PNG per formula for a visual check.

#[cfg(feature = "ratex")]
mod measure;
#[cfg(feature = "png")]
mod png;

fn main() {
    #[cfg(feature = "ratex")]
    {
        let args: Vec<String> = std::env::args().collect();
        match args.as_slice() {
            #[cfg(feature = "png")]
            [_, flag, dir] if flag == "--png" => {
                if let Err(reason) = measure::write_pngs(std::path::Path::new(dir)) {
                    eprintln!("{reason}");
                    std::process::exit(1);
                }
            }
            _ => measure::run(),
        }
    }
}
