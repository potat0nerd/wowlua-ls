//! `wowlua_ls format`, run as a user runs it: what it writes, and what it leaves alone.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A folder of its own with these files, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Folder {
        let dir = std::env::temp_dir().join(format!("wowlua_format_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (file, text) in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Folder(dir)
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.0.join(file)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn format(paths: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_wowlua_ls")).arg("format").args(paths).output().unwrap()
}

const UNFORMATTED: &str = "if a then\nb( 1)\nend\n";
const FORMATTED: &str = "if a then\n    b(1)\nend\n";

#[test]
fn leaves_libraries_and_ignored_files_alone() {
    let folder = Folder::new("library", &[
        (".wowluarc.json", r#"{ "library": ["Libs/"], "ignore": ["Old/"] }"#),
        ("Libs/lib.lua", UNFORMATTED), ("Old/old.lua", UNFORMATTED), ("a.lua", UNFORMATTED),
    ]);
    assert!(format(&[&folder.0]).status.success());
    assert_eq!([folder.read("a.lua"), folder.read("Libs/lib.lua"), folder.read("Old/old.lua")], [FORMATTED, UNFORMATTED, UNFORMATTED]);
}

/// Which files are a library's isn't known then, so none is written.
#[test]
fn writes_nothing_under_a_config_that_cant_be_read() {
    let broken = "{ \"library\": [\"Libs/\"], }";
    let folder = Folder::new("config", &[
        ("first/a.lua", UNFORMATTED), ("second/.wowluarc.json", broken), ("second/Libs/lib.lua", UNFORMATTED), ("second/b.lua", UNFORMATTED),
    ]);
    // The config may be the folder's, one below it or one above it.
    for path in [folder.0.join("second"), folder.0.clone(), folder.0.join("second/Libs")] {
        let output = format(&[&path]);
        assert!(!output.status.success(), "{}", path.display());
        assert!(String::from_utf8_lossy(&output.stderr).contains(".wowluarc.json"), "{output:?}");
    }
    assert_eq!([folder.read("first/a.lua"), folder.read("second/Libs/lib.lua"), folder.read("second/b.lua")], [UNFORMATTED; 3]);
}

#[test]
fn formats_lua_and_xml_files_only() {
    let folder = Folder::new("types", &[("settings.ini", "key   =   1\n"), ("Demo.toc", "## Title:  Demo\n"), ("a.lua", UNFORMATTED)]);
    let output = format(&[&folder.0.join("settings.ini"), &folder.0.join("Demo.toc"), &folder.0.join("a.lua")]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!([folder.read("settings.ini"), folder.read("Demo.toc"), folder.read("a.lua")], ["key   =   1\n", "## Title:  Demo\n", FORMATTED]);
    assert!(String::from_utf8_lossy(&output.stderr).contains("settings.ini"), "says so: {output:?}");
}

/// Attributes and arguments lined up under the first one aren't a level of indentation.
#[test]
fn wrapped_lines_dont_set_the_indentation() {
    let frame = "    <Frame name=\"A\"\n           inherits=\"B\">\n        <Size x=\"1\"/>\n    </Frame>\n";
    let xml = format!("<Ui>\n{}</Ui>\n", frame.repeat(4));
    let call = "call(first,\n     second)\n";
    let lua = format!("{0}if a then\n  b()\nend\n{0}{0}", call);
    let folder = Folder::new("wrapped", &[("a.xml", &xml), ("a.lua", &lua)]);
    assert!(format(&[&folder.0]).status.success());
    assert_eq!(folder.read("a.xml"), xml);
    assert!(folder.read("a.lua").contains("if a then\n  b()\nend\n"), "{}", folder.read("a.lua"));
}
