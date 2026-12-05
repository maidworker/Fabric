// custom compiler - trademarked by wudk

fn main() {
    std::process::exit(fabric::fpm::main_with(std::env::args().skip(1).collect()));
}
