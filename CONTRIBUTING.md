# Contributing

Thank you for the interest in Clareza. There are several ways to help:

- [report a problem](#3-problems) or [suggest an idea](#4-ideas-and-changes);
- [improve the code](#6-code);
- [translate the program](#7-texts-and-translations);
- improve the documentation, which has [its own repository and rules](https://github.com/dglsdws/clareza-docs/blob/main/CONTRIBUTING.md);
- [create an extension](#8-extensions-and-scripts), which does not need to be sent here.

Issues, pull requests, code and comments are in English. A machine translation of a text of yours is fine.

## 1. Contributor agreement

Every contribution of code, text, translation or image to this repository depends on accepting the [contributor agreement](CLA.md). In it, the contributor:

- keeps the ownership of the contribution and may use it for any other purpose;
- authorizes the project to use the contribution and to license it under any license, provided that it also remains under the license in force when it was submitted.

The agreement is accepted once, by means of a comment in the first pull request:

> I have read the Clareza Contributor License Agreement and I accept it.

Whoever contributes as part of their job needs the approval of their employer.

## 2. Third-party work

A contribution that includes work by other people must state, in the description of the pull request:

1. which parts are not by the contributor, and who their author is;
2. where they come from and what their license is, which must be compatible with GPL-3.0-or-later.

This work does not become covered by the contributor agreement. It may be refused if its license restricts that of the project.

## 3. Problems

Open an issue with:

- the version of Clareza, which is in the About window, and the operating system;
- the steps that lead to the problem, what was expected and what happened instead;
- when the problem depends on the model, an IFC file that shows it.

Mistakes in the documentation are reported in [its own repository](https://github.com/dglsdws/clareza-docs/issues).

The file does not need to be the project that you were working on. A generic model, made only to show the problem, is even better: one wall with one window, for example.

Issues are public. Do not attach files of clients, or any other that you are not allowed to publish.

A security flaw must not be reported in an issue. Use **Report a vulnerability**, in the Security tab of the repository, which only the maintainer sees.

## 4. Ideas and changes

A small correction can come straight as a pull request. For a new feature, a new library or a change in how something works, open an issue first and wait for an answer: it may be out of the scope of the project, or already under way.

Each pull request deals with one subject, and its description says what changes, why, and how it was tested.

Clareza is maintained by one person, and there is no deadline for an answer.

## 5. Use of AI

AI tools are allowed, with a person in charge. Whoever sends the contribution is its author and answers for all of it, no matter how it was written.

1. Read, understand and test everything that you send. Be ready to explain any part of it in the review.
2. Say in the pull request when a significant part was made with AI, and with which tool.
3. Write the description of the pull request, the issues and the answers in your own words. Comments in the code may be written by AI, as long as they are correct and clear.
4. Do not let an agent open issues or pull requests, or answer in them, by itself.

A contribution that does not follow these rules may be closed without a review.

## 6. Code

The [README](README.md) says how to build the program and what is in each folder. Before sending, run:

```
cargo fmt --all
cargo clippy --workspace --all-targets
cargo test --workspace
```

- **One category of tests:** `cargo xtask test gui` runs only the tests of the window. The others are `core`, `cli`, `mcp` and `scripting`. The core is also divided: `cargo xtask test core geometry`, or `reading`, `checks`, `editing` and `project`.
- **Tests:** what changes has a test. For a corrected problem, it is one that failed before. Tests are in a file of their own, next to the code: `undo.rs` and `undo_tests.rs`.
- **Where things go:** a new feature starts in `clareza-core`, or in a library that it uses. From there it goes to the window, the command line, the AI tools and the scripts.
- **Libraries:** a new one needs to be agreed on first, and its license must be compatible with GPL-3.0-or-later.
- **`unsafe`:** not used. The only exception in our code is explained in `crates/clareza-app/src/open_files.rs`.

### Core of the program

People rely on Clareza to approve models and to change their files. These parts need more care: reading and writing IFC, geometry, integrity, IDS, rules, clashes, editing and cleaning.

A change in them is agreed on in an issue first, even when it is small. The pull request explains how it works, why it was done that way, and with which models it was tested.

There are also tests with sample models, in a private repository. The maintainer runs them before accepting a change.

## 7. Texts and translations

New texts are written only in English, in `crates/clareza-i18n/locales/en`, with the words of the [glossary](crates/clareza-i18n/GLOSSARY.md). Until they are translated, they appear in English in the other languages.

- When the meaning of a text changes, give it a new name and delete the old one from every language. Otherwise, the old translation would remain.
- Translations are made later, by the maintainer or by other people.
- AI tools and machine translation are allowed, as in the code: whoever sends the translation is a native or fluent speaker of the language, has checked every text and answers for it.

To translate the program into another language, copy the folder `en` and translate its files, except `ai-only.ftl`: only the AI reads it, always in English. In **File › Settings › Language**, **Choose folder…** shows the result without building the program.

## 8. Extensions and scripts

They do not need to be part of Clareza. Publish yours wherever you prefer, under the license that you choose: see [COPYRIGHT.md](COPYRIGHT.md#1-extensions).

## 9. Decisions

Douglas Wellington dos Santos ([dglsdws](https://github.com/dglsdws)) maintains the project and decides on its scope, on what is accepted and on its license.

## 10. Credits

The authors of accepted contributions are listed in [CREDITS.md](CREDITS.md) and in the About window of the program, under the name that they choose. Code, translations and documentation have separate lists. Whoever prefers not to be listed may ask for it.
