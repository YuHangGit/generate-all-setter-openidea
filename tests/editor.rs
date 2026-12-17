use generate_all_setter::GenerateAllSetter;
use openidea_plugin::{
    Error, Plugin, Range,
    mock::MockHost,
    providers::{Document, Providers},
    text,
};
fn doc(s: &str, lang: &str) -> (Document, Range) {
    let at = s.find('|').unwrap();
    let body = s.replacen('|', "", 1);
    let p = text::position(&body, at);
    (
        Document {
            path: "/project/app/Example.java".into(),
            text: body,
            language: lang.into(),
            version: 42,
        },
        Range::new(p, p),
    )
}
fn action(s: &str, lang: &str, id: &str) -> Result<String, Error> {
    let (d, r) = doc(s, lang);
    let actions = GenerateAllSetter.code_actions(&d, r);
    let a = actions
        .iter()
        .find(|a| a.data.as_ref().unwrap().ends_with(&format!(":{id}")))
        .unwrap_or_else(|| panic!("missing {id} in {actions:?} for {s}"));
    let result = GenerateAllSetter.resolve_code_action(&d, a.clone())?;
    let edits = &result.edits[0].1;
    let mut out = d.text.clone();
    for e in edits {
        let start = text::offset(&d.text, e.range.start).unwrap();
        let end = text::offset(&d.text, e.range.end).unwrap();
        out.replace_range(start..end, &e.text)
    }
    Ok(out)
}
fn java(s: &str, id: &str) -> String {
    action(s, "java", id).unwrap()
}
const BEAN: &str = r#"@Data @Builder @Accessors(chain = true)
class User {
    private String name;
    private int age;
    private boolean active;
    private static String ignored;
    private final long id = 2L;
}"#;
fn sample(line: &str) -> String {
    format!(
        "{BEAN}\nclass Example {{\n    void run() {{\n        User user = new User();\n        {line}\n    }}\n}}"
    )
}
#[test]
fn postfix() {
    let _h = MockHost::install();
    for (prefix, expected) in [
        ("user.allset", "user.setName(\"\");"),
        ("user.allsetn", "user.setAge();"),
        ("user.allaccessor", ".setActive(false);"),
        ("user.allget", "boolean active = user.isActive();"),
        ("User.allbuilder", "User.builder()"),
    ] {
        let (d, r) = doc(&sample(&format!("{prefix}|;")), "java");
        let items = GenerateAllSetter.completion_list(&d, r.start, None).items;
        let item = items
            .iter()
            .find(|c| c.label == prefix.split('.').nth(1).unwrap())
            .unwrap_or_else(|| panic!("{prefix}: {items:?}"));
        let range = item.replace.unwrap();
        assert_eq!(
            &d.text[text::offset(&d.text, range.start).unwrap()
                ..text::offset(&d.text, range.end).unwrap()],
            format!("{prefix};")
        );
        assert!(item.insert_text.contains(expected), "{}", item.insert_text);
        assert!(!item.insert_text.contains("Ignored"));
        assert!(!item.insert_text.contains("setId"));
    }
}
#[test]
fn command_undo_and_import() {
    let h = MockHost::install().with_capabilities(&[
        "editor.read",
        "editor.write",
        "project.read",
        "code.semantics",
    ]);
    let s =
        "package example;\nclass X {\n    void test() {\n        User u = new User();\n    }\n}";
    h.add_file(
        "/project/app/User.java",
        "package example; class User { public void setValues(java.util.List<Long> values){} }",
    );
    h.open_editor("/project/app/X.java", "java", s, &[(3, 9, 3, 9)]);
    let v = h.editor_version();
    h.answer_next_prompt(Some(&["allset"]));
    GenerateAllSetter
        .run_command("generate", &h.invocation(), None)
        .unwrap();
    assert_eq!(h.editor_version(), v + 1);
    assert!(h.editor_text().contains("import java.util.ArrayList;"));
    assert!(
        h.editor_text()
            .contains("\n        u.setValues(new ArrayList<>());")
    );
}
#[test]
fn inherits_generics_and_ignores_comments() {
    let h = MockHost::install();
    h.add_file(
        "/project/app/Base.java",
        "class Base<T> { void setValue(T value) {} public T getValue(){ return null; } }",
    );
    h.add_file(
        "/project/app/Child.java",
        r#"class Child extends Base<String> {
 // void setSecret(String x){}
 private void setPrivate(String x){}
 public void setAge(int value){}
 public void setBad(String a, int b){}
 }"#,
    );
    let s = "class X {\nvoid run() {\n  Child |c = new Child(); // 中文🌟\n}\n}";
    let out = java(s, "allset");
    assert!(
        out.contains("// 中文🌟\n  c.setAge(0);\n  c.setValue(\"\");"),
        "{out}"
    );
    assert!(!out.contains("setSecret"));
    assert!(!out.contains("setPrivate"));
    assert!(!out.contains("setBad"));
}
#[test]
fn kotlin_and_groovy() {
    let h = MockHost::install();
    h.add_file(
        "/project/app/Person.kt",
        "data class Person(var name: String, var age: Int, val id: Long)",
    );
    let s = action(
        "fun f(){\n    val |p = Person(\"\", 0, 1)\n}",
        "kotlin",
        "allset",
    )
    .unwrap();
    assert!(s.contains("p.name = \"\"\n    p.age = 0"), "{s}");
    assert!(!s.contains("p.id"));
    h.add_file(
        "/project/app/User.groovy",
        "class User {\n String name\n int age\n}",
    );
    let s = action("def f(){\n    def |u = new User()\n}", "groovy", "allset").unwrap();
    assert!(s.contains("u.setName(\"\")\n    u.setAge(0)"), "{s}");
}
#[test]
fn convert_and_builder() {
    let _h = MockHost::install();
    let s =
        format!("{BEAN}\nclass Example {{\n    User convert(User source) {{\n    |\n    }}\n}}");
    for (op, expr) in [
        ("convert", "user.setName(source.getName());"),
        ("convertbuilder", ".name(source.getName())"),
    ] {
        let out = java(&s, op);
        assert!(out.contains(expr), "{out}");
        assert!(out.contains("if (source == null) return null;"));
        assert!(out.contains("return user;"))
    }
    let out = java(
        &s.replace("User convert(User", "List<User> convert(List<User>"),
        "convert",
    );
    assert!(out.contains("for (User item : source)"), "{out}");
    assert!(out.contains("results.add(user);"));
}
#[test]
fn from_variable_and_test_engines() {
    let h = MockHost::install();
    let s = sample("User |copy = new User();");
    assert!(java(&s, "from").contains("copy.setName(user.getName());"));
    for (eng, expected) in [
        ("JDK", "assert Objects.equals(0, copy.getAge());"),
        ("JUnit 4", "Assert.assertEquals(0, copy.getAge());"),
        ("JUnit 5", "Assertions.assertEquals(0, copy.getAge());"),
        ("TestNG", "Assert.assertEquals(copy.getAge(), 0);"),
        (
            "AssertJ",
            "Assertions.assertThat(copy.getAge()).isEqualTo(0);",
        ),
    ] {
        h.set_setting("engine", &format!("\"{eng}\""));
        let out = java(&s, "assert");
        assert!(out.contains(expected), "{out}");
        assert!(java(&s, "nonnull").contains(if eng == "JDK" {
            "copy != null"
        } else if eng == "AssertJ" {
            "isNotNull()"
        } else {
            "assertNotNull(copy)"
        }))
    }
}
#[test]
fn templates_and_defaults() {
    let h = MockHost::install();
    let s = sample("User |copy = new User();");
    h.set_setting("defaults", r#""{\"int\":\"42\"}""#);
    assert!(java(&s, "allset").contains("copy.setAge(42);"));
    h.set_setting(
        "template",
        r##""#foreach($field in $fields)$variableName.$field.setter($field.value);\n#end""##,
    );
    assert!(java(&s, "template").contains("copy.setAge(42);"));
    h.set_setting("guava", "true");
    let out = java("class Example {\n List<String> f(){|}\n}", "return");
    assert!(out.contains("return Lists.newArrayList();"), "{out}");
}
#[test]
fn stale_action_and_no_unrelated_expansion() {
    let _h = MockHost::install();
    let (mut d, r) = doc(&sample("User |copy = new User();"), "java");
    let a = GenerateAllSetter.code_actions(&d, r).remove(0);
    d.version += 1;
    assert_eq!(
        GenerateAllSetter.resolve_code_action(&d, a),
        Err(Error::Stale)
    );
    for line in [
        "// user.allset|",
        "\"user.allset|\"",
        "unresolved.allset|",
        "user.allset| + x",
    ] {
        let (d, r) = doc(&sample(line), "java");
        assert!(
            GenerateAllSetter
                .completion_list(&d, r.start, None)
                .items
                .is_empty()
        )
    }
}
#[test]
fn java_compile_generated() {
    let _h = MockHost::install();
    let src = r#"import java.util.List;
class Source { String getTitle(){return "";} }
class Target { public void setTitle(String title){} }
class Example {
    List<Target> map(List<Source> input) {
        |
    }
}"#;
    let out = java(src, "convert");
    let dir = std::env::temp_dir().join(format!("generate-all-setter-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Example.java"), &out).unwrap();
    let run = std::process::Command::new("javac")
        .current_dir(&dir)
        .args(["-proc:none", "Example.java"])
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{out}\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    std::fs::remove_dir_all(dir).unwrap();
}
