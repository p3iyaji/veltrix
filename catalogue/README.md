# Catalogue source data and signing tooling

This folder will hold the source data for the signed catalogue bundle (`tar.zst`, versioned `YYYY.MM.N`): runtime versions, end-of-life dates, image digests and extensions.

**Signing keys are never stored here or anywhere in this repository (SR-20).** Bundles are signed offline, after the diff of each new bundle has been reviewed.

See the [Catalogue and Compatibility Specification](../docs/specs/catalogue-compatibility-specification.md).
