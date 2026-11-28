// build script - compiles the .slint files into rust code
// nothing fancy here, just what slint needs

fn main() {
    slint_build::compile("ui/main.slint").expect("slint build failed, check ui/main.slint for errors");
}
