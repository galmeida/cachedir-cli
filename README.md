# cachedir-cli

`cachedir` is a small CLI to create, remove or validate `CACHEDIR.TAG` files as defined by the [Cache Directory Tagging Specification](https://bford.info/cachedir/). Backup tools such as `tar --exclude-caches`, restic, borg and others can skip tagged directories.

Built on the [`cachedir`](https://docs.rs/cachedir) crate.

## Install

This installs a `cachedir` command:

```sh
cargo install --git https://github.com/galmeida/cachedir-cli
```

## Usage

```sh
cachedir -a DIR     # add a tag (asks for confirmation)
cachedir -d DIR     # delete the tag (asks for confirmation)
cachedir -v DIR     # validate: exit 0 if DIR has a valid tag, 1 otherwise
cachedir -af DIR    # -f / --force skips confirmation
```

## License

MIT. See [LICENSE](LICENSE).
