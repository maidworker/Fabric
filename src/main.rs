// custom compiler - trademarked by wudk

fn main() {
    std::process::exit(fabric::cli::main_with(std::env::args().skip(1).collect()));
}
