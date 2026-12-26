# Working on Aftercast

## Every change raises the version

No change goes to `main` without a new version, however small. Choose by what it means to the
person using Aftercast:

- **patch** (1.1.0 to 1.1.1): something fixed, or changed inside, in the docs or in the build,
  with nothing new to use.
- **minor** (1.1.0 to 1.2.0): something new, or something that works differently, and what people
  have goes on working.
- **major** (1.1.0 to 2.0.0): what people have stops working as it is: a command, a setting, a
  project or an add-on needs changing by hand.

Several changes that go out together get one new version, the highest any of them needs.

With the change:

1. Set the version in `Cargo.toml` (`[workspace.package]`), `app/package.json` and
   `app/package-lock.json`, and run `cargo check` so `Cargo.lock` follows. Overlay plugins have
   versions of their own.
2. Say what changed in `docs/releases/v<version>.md`, in words for the people who use it.

Publishing it is in [docs/updates.md](docs/updates.md#releasing).
