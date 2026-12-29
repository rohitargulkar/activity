fn main() {
    println!("cargo:rerun-if-changed=activity.rc");
    println!("cargo:rerun-if-changed=assets/activity.ico");
    let _ = embed_resource::compile("activity.rc", embed_resource::NONE);
}
