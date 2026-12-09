Upstream test data for the engine's version-constraint parsers (E12-04), converted to JSON by
`extract.py`, which reads the upstream test files **as text** (nothing from either project is
run):

| File | Upstream | Licence |
|---|---|---|
| `composer.json` | composer/semver 3.6.0: `tests/VersionParserTest.php`, `SemverTest.php`, `ComparatorTest.php` data providers | MIT |
| `npm.json` | node-semver v7.8.6: `test/fixtures/*.js` (rows with `loose` or `includePrerelease` options left out) | ISC |

To regenerate: download both projects at those tags (composer/semver's release archive leaves
out `tests/`; fetch them from the tag), then
`python3 extract.py <composer/semver> <node-semver>`.

Their licences are in `LICENSE-composer-semver` and `LICENSE-node-semver`.
