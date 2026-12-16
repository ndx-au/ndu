use std::fmt::Write as _;
use std::path::Path;
use std::{env, fs};

const SKILLS: [&str; 7] = [
    "ndu",
    "ndu-build",
    "ndu-install",
    "ndu-ops-man",
    "ndu-ops-mon",
    "ndu-rcop",
    "ndu-sleepi",
];

fn emit_files(root: &Path, dir: &Path, output: &mut String) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .expect("read shipped skill directory")
        .map(|entry| entry.expect("read shipped skill entry"))
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let kind = entry.file_type().expect("inspect shipped skill entry");
        if kind.is_dir() {
            emit_files(root, &path, output);
        } else {
            assert!(
                kind.is_file(),
                "skill assets must be regular files: {path:?}"
            );
            let relative = path.strip_prefix(root).expect("asset inside skill");
            writeln!(
                output,
                "    ({:?}, include_bytes!({:?})),",
                relative
                    .to_str()
                    .expect("UTF-8 skill path")
                    .replace('\\', "/"),
                path.to_str().expect("UTF-8 source path")
            )
            .unwrap();
        }
    }
}

fn main() {
    let root =
        Path::new(&env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest dir")).join("skills");
    println!("cargo:rerun-if-changed=skills");
    let mut output = "const SHIPPED_SKILLS: &[(&str, SkillAssets)] = &[\n".to_string();
    for name in SKILLS {
        let skill = root.join(name);
        assert!(
            skill.join("SKILL.md").is_file(),
            "missing canonical skill: {name}"
        );
        writeln!(output, "({name:?}, &[").unwrap();
        emit_files(&skill, &skill, &mut output);
        output.push_str("]),\n");
    }
    output.push_str("];\n");
    fs::write(
        Path::new(&env::var_os("OUT_DIR").expect("Cargo OUT_DIR")).join("shipped_skills.rs"),
        output,
    )
    .expect("write skill asset index");
}
