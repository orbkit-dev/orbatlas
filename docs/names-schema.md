# names/ — what orbatlas adds to the schema

`names/<library>.yaml` is specified by ps4-abi's `docs/names-schema.md` at f6c51e4, which
orbatlas carries (`atlas-choices`, `names::read`, `names::write`, `names::check_all`). This page
holds only what orbatlas has added since. Every addition is additive: a file without it reads,
checks and writes back as it did, and a reader that does not know it keeps it untouched.

## Objects (ATL-16)

A person's name for a **data object** an image exports, or imports from another library, keyed by
its NID. The decompiler's C shows the object by this name (a person's name wins over ps4libdoc's,
which wins over the bare NID), and says where the name came from. Objects reach no header.

```yaml
objects:
- {"nid": "f7uOxY9mM1U", "name": "__stack_chk_guard", "type": "uint64_t", "sources": [{"for": ["name"], "kind": "reading", "image": "libkernel.sprx", "at": "0x5e2c"}, {"for": ["type"], "kind": "reading", "image": "libkernel.sprx", "at": "0x5e2c"}]}
```

One JSON object per line, as a label or a binding is.

| key | | |
|---|---|---|
| `nid` | required | the object's NID: eleven characters of `A-Z a-z 0-9 + -` |
| `library` | optional | the library that exports it, for an object this library imports; left out for this library's own export |
| `name` | required | a C identifier. It need not hash to the NID: where it does it is the export's own name, where it does not it is a person's name for a datum no name is known for |
| `type` | optional | a C spelling; given to a named object only |
| `sources` | required | a clean source (decision-18) backing the `name`, and the `type` where there is one |
| `note` | optional | |

What `check` refuses of an object, each as it is typed:

| code | when |
|---|---|
| `bad-object` | not a JSON object; a `nid` that is no NID; a `name` that is no C identifier; an empty `library` or `type` |
| `duplicate-object` | a second entry for one `nid` and `library` |
| `unknown-key` | a key outside the table above |
| `missing-source` | no source backs the name, or the type |

An object the image does not export, an address of its own data, is named in
`annotations/<platform>/<firmware>/<library>.yaml` as a global instead (ps4-abi decision-38),
keyed to that image: names/ holds what is keyed by a NID, annotations/ what is keyed by an
address.
