# GenerateAllSetter for OpenIDEA

Generate calls for an existing object directly in the editor. This is an independent, unofficial Rust implementation by YuHangGit inspired by [bruceGe's GenerateAllSetter](https://github.com/gejun123456/intellij-generateAllSetMethod) for IntelliJ IDEA, using its 2.8.5 behavior as a reference.

## Quick start

Install **GenerateAllSetter** by **YuHangGit** from the OpenIDEA marketplace once listed, or download the signed `.oiplugin` from [Releases](https://github.com/YuHangGit/generate-all-setter-openidea/releases) and install from disk. Requires OpenIDEA plugin API 1.23 (OpenIDEA 0.1.60).

Put the caret on a Java variable declaration and press **Option + Enter** on macOS or **Alt + Enter** on Windows and Linux. Choose a generation action. The **GenerateAllSetter** command is also available from the editor context menu and can be bound in Keymap.

For example, given a User with writable name, age and active properties, type `user.allset` on its own line and accept the completion.

```java
User user = new User();
user.setName("");
user.setAge(0);
user.setActive(false);
```

| Java completion | Result |
| --- | --- |
| `user.allset` | Setter calls with type-based defaults |
| `user.allsetn` | Empty argument lists to fill in manually |
| `user.allget` | Local declarations for readable properties |
| `user.allaccessor` | Chained calls for fluent setters |
| `User.allbuilder` | A builder chain with defaults and a terminal build call |

## Converters and tests

- In an empty Java method such as `UserDto convert(User user) {}`, choose a setter or builder converter. Matching uses property names and compatible declared types. List and Set mappings support a collection parameter and produce a loop.
- On an existing target variable choose **Copy matching properties from a variable**. Select a source if several are available.
- Use **Assert all getters** or **Assert not null**. Auto detection uses imports and root Maven or Gradle dependencies. You can select JUnit 4, JUnit 5, AssertJ, TestNG or JDK assertions explicitly.
- Generate a default return value in an empty method returning a List, Set, Map or Optional.
- Kotlin mutable properties and Groovy bean properties have a basic setter action.

## Settings

In plugin settings, select the test framework, enable Guava factories if available, or set **Default expressions by type** to a JSON object such as `{"String":"\"sample\"","int":"42"}`. The custom template accepts `$className`, `$variableName` and a single `#foreach($field in $fields)...#end` loop with `$field.name`, `$field.type`, `$field.getter`, `$field.setter` and `$field.value`. You can also use the upstream setter example with a line-oriented `#foreach($method in $theClass.methods)` loop, setter name checks, parameter type comparisons and literal defaults. This restricted interpreter cannot execute scripts or arbitrary Velocity expressions.

## Scope and permissions

The plugin reads source declarations, common Lombok annotations and source-visible parent classes. It uses the project index for completions and can query the language server for actions. Results depend on available source and indexing. Try the command on the declaration if a completion is missing. For compiled dependencies, actions can use method signatures exposed by JDT virtual documents. Missing signatures, advanced generic inference, custom annotation processors, complex expressions and dynamic Groovy metaprogramming may require manual edits. Review the generated code, especially placeholder arguments and default values.

- `project.read` looks up source types, imports and build dependencies.
- `code.semantics` locates type definitions through the IDE in trusted projects.
- `editor.read` obtains the current document and caret for the command.
- `editor.write` applies the selected generation and imports in one versioned edit.

No network access, process execution or project-wide write capability is requested.

## Build and test

Use stable Rust, JDK 17 or later, and the [OpenIDEA CLI](https://github.com/l0ng-ai/openidea/releases/tag/v0.1.60). From a clean checkout, copy the official SDK into the ignored `.sdk` directory.

```sh
git clone --depth 1 --branch v0.1.60 --filter=blob:none --sparse https://github.com/l0ng-ai/openidea.git ../openidea-sdk
git -C ../openidea-sdk sparse-checkout set sdk/rust/openidea-plugin
cp -R ../openidea-sdk/sdk/rust/openidea-plugin .sdk
rustup target add wasm32-wasip2
cargo test --locked
cargo build --locked --release --target wasm32-wasip2
mkdir -p dist
cp target/wasm32-wasip2/release/generate_all_setter.wasm dist/plugin.wasm
openidea-plugin check .
openidea-plugin pack . --out generate-all-setter.oiplugin
```

CI pins the SDK revision and checks the CLI download. Signing uses a local publisher key. The verification job receives only the public signature.

## License and credits

Copyright 2026 YuHangGit. This implementation is distributed under [GPL version 2 or later](LICENSE). The upstream IntelliJ plugin is copyright bruce.ge and contributors, licensed under [GPL version 2](https://github.com/gejun123456/intellij-generateAllSetMethod/blob/master/license). No upstream Java binaries, artwork or source files are bundled. OpenIDEA's Rust SDK is [Apache-2.0](https://github.com/l0ng-ai/openidea/blob/v0.1.60/sdk/rust/openidea-plugin/Cargo.toml). See [NOTICE](NOTICE) for third-party notices.
