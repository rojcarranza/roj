# Wiki fixtures

Pages of two public wikis of the Apache Software Foundation, read without a sign-in in December 2026 and turned into Markdown, Apache License 2.0.
`maven/` and `hive/` stand for a person's own documentation in the tests of `roj wiki`.

- `maven/` from <https://cwiki.apache.org/confluence/spaces/MAVEN>: OutOfMemoryError (page 4588986, version 10), ConnectException (30740239, version 5), NoPluginFoundForPrefixException (4589160, version 2) and LifecyclePhaseNotFoundException (5604505, version 3).
- `hive/` from <https://cwiki.apache.org/confluence/spaces/Hive>: Setting Up Hive with Docker (282102281, version 9) and LanguageManual GroupBy (27362038, version 13).
- `confluence/` holds pages as `confluence-cli` 2.31.7 printed them from the same wiki, with their text in Confluence's own format, for the tests that copy a space: the four Maven pages above, the page over them, Errors and Solutions (4588981, version 4), and WebHCat Reference Status of the Hive space (34015941, version 9).
  People's names and the fields no test uses are left out.
