#!/usr/bin/env python3
"""Build and roll back a signed synthetic import in caller-owned scratch."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib

PIN = "1.97.1"
PRODUCTS = ("sleepi", "resource-cop", "ops-man", "ops-mon")
MIT = (Path(__file__).resolve().parents[1] / "LICENSE").read_text()


def run(directory, *command):
    result = subprocess.run(
        command, cwd=directory, capture_output=True, text=True, check=False
    )
    if result.returncode:
        raise RuntimeError(f"{' '.join(command)}: {result.stderr.strip()}")
    return result.stdout.strip()


def git(directory, *args):
    return run(directory, "git", *args)


def commit(directory, message):
    git(directory, "add", "--all")
    git(directory, "commit", "-S", "-qm", message)
    revision = git(directory, "rev-parse", "HEAD")
    git(directory, "verify-commit", revision)
    identity = git(directory, "show", "-s", "--format=%ae %ce", revision)
    if identity != "agents@ndx.video agents@ndx.video":
        raise RuntimeError("unexpected fixture signer identity")
    return revision


def fixture(directory, package, license_name="MIT"):
    directory.mkdir()
    (directory / "src").mkdir()
    (directory / "LICENSE").write_text(MIT)
    (directory / "Cargo.toml").write_text(
        f'[package]\nname = "{package}"\nversion = "0.1.0"\n'
        f'edition = "2024"\nlicense = "{license_name}"\n'
    )
    (directory / "src/lib.rs").write_text(
        'pub fn label() -> &\'static str { env!("CARGO_PKG_NAME") }\n'
        '#[test]\nfn package_label() { assert_eq!(label(), '
        f'"{package}"); }}\n'
    )
    git(directory, "init", "-q")
    run(directory, "cargo", "generate-lockfile", "--offline")
    return commit(directory, f"Fixture for {package}")


def import_tree(root, source, revision, selector):
    if selector not in PRODUCTS or (root / selector).exists() or (root / selector).is_symlink():
        raise RuntimeError("product path rejected")
    git(source, "verify-commit", revision)
    manifest = tomllib.loads(git(source, "show", f"{revision}:Cargo.toml"))
    if manifest["package"]["license"] != "MIT":
        raise RuntimeError("source license rejected")
    git(root, "fetch", "--no-tags", str(source), revision)
    git(root, "read-tree", f"--prefix={selector}/", "-u", revision)
    imported_tree = git(root, "write-tree")
    if git(root, "rev-parse", f"{imported_tree}:{selector}") != git(
        source, "rev-parse", f"{revision}^{{tree}}"
    ):
        raise RuntimeError("imported product tree differs from signed source")


def locked_check(directory, *selection):
    run(directory, "cargo", "test", "--locked", "--offline", "-j", "1", *selection)


def package_names(directory):
    metadata = json.loads(
        run(directory, "cargo", "metadata", "--locked", "--offline", "--format-version=1")
    )
    return sorted(p["name"] for p in metadata["packages"])


def exercise(scratch, control):
    if run(scratch, "rustc", "--version").split()[1] != PIN:
        raise RuntimeError(f"load Rust {PIN} before running the rehearsal")
    root = scratch / "suite"
    anchor = fixture(root, "ndu-fixture")
    anchor_tree = git(root, "rev-parse", f"{anchor}^{{tree}}")
    lock_before = (root / "Cargo.lock").read_bytes()
    locked_check(root, "-p", "ndu-fixture")
    # A detached HEAD makes rollback a checkout of the preserved signed anchor.
    git(root, "checkout", "--detach", anchor)
    for index, selector in enumerate(PRODUCTS):
        source = scratch / f"source-{selector}"
        package = f"{selector}-fixture"
        license_name = "Apache-2.0" if control == "license" and not index else "MIT"
        revision = fixture(source, package, license_name)
        locked_check(source, "-p", package)
        prefix = "../escaped" if control == "path" and not index else selector
        import_tree(root, source, revision, prefix)
        if (root / selector / "Cargo.lock").read_bytes() != (source / "Cargo.lock").read_bytes():
            raise RuntimeError("standalone lock changed during import")
        (root / selector / "Cargo.lock").unlink()
        manifest_path = root / selector / "Cargo.toml"
        manifest_path.write_text(
            manifest_path.read_text().replace(
                'edition = "2024"\nlicense = "MIT"',
                "edition.workspace = true\nlicense.workspace = true\n"
                "rust-version.workspace = true",
            )
        )
    selection = ", ".join(json.dumps(product) for product in PRODUCTS)
    with (root / "Cargo.toml").open("a") as manifest:
        manifest.write(
            f'\n[workspace]\nresolver = "3"\nmembers = [{selection}]\n'
            f'\n[workspace.package]\nedition = "2024"\nlicense = "MIT"\n'
            f'rust-version = "{PIN}"\n'
        )
    run(root, "cargo", "generate-lockfile", "--offline")
    integrated = commit(root, "Rehearse detached suite workspace")
    packages = sorted(["ndu-fixture", *(f"{p}-fixture" for p in PRODUCTS)])
    if package_names(root) != packages:
        raise RuntimeError("workspace package set differs")
    for package in packages:
        locked_check(root, "-p", package)
    locked_check(root, "--workspace")
    print(f"Integrated package checks passed for {', '.join(packages)}")
    checkout = integrated if control == "rollback" else anchor
    git(root, "checkout", "--detach", checkout)
    actual_tree = git(root, "rev-parse", "HEAD^{tree}")
    if (
        git(root, "rev-parse", "HEAD") != anchor
        or actual_tree != anchor_tree
        or (root / "Cargo.lock").read_bytes() != lock_before
        or package_names(root) != ["ndu-fixture"]
        or any((root / product).exists() for product in PRODUCTS)
        or git(root, "status", "--porcelain")
    ):
        raise RuntimeError("rollback anchor, tree, lock or package set differs")
    locked_check(root, "-p", "ndu-fixture")
    print(f"Verified signed anchor and exact rollback to {anchor} ({anchor_tree})")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scratch", type=Path, required=True)
    parser.add_argument("--control", choices=("license", "path", "rollback"))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="workspace-", dir=args.scratch) as path:
        scratch = Path(path)
        os.environ["CARGO_TARGET_DIR"] = str(scratch / "target")
        try:
            exercise(scratch, args.control)
        except RuntimeError as error:
            parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
