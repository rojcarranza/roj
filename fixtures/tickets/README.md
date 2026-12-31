# Ticket fixtures

Tickets of two public Jiras, read without a sign-in on 30 December 2026.
People's names are replaced, and fields that nothing reads are left out.

- `data-center.json` is what `jira-cli` 1.7.0 printed for `issue view FLINK-24847 --raw` on the Apache Software Foundation's Jira, a Data Center one (<https://issues.apache.org/jira/browse/FLINK-24847>), Apache License 2.0.
  That Jira has no field for acceptance criteria, so `customfield_10035` holds the list that ends the description of [SPARK-38719](https://issues.apache.org/jira/browse/SPARK-38719).
- `list.json` is what it printed there for `issue list --raw` with a query for HUDI-9455, HUDI-9449 and HUDI-9283.
- `cloud.json` and `cloud-comment.json` are `issue view --raw` of [HHH-17404](https://hibernate.atlassian.net/browse/HHH-17404) and [HHH-21548](https://hibernate.atlassian.net/browse/HHH-21548) on the Hibernate project's Jira Cloud.
- `markup.txt` is the description of [HBASE-30762](https://issues.apache.org/jira/browse/HBASE-30762) and `document.json` that of [HHH-21560](https://hibernate.atlassian.net/browse/HHH-21560), each beside the Markdown it should become, written by hand.

The messages in `crates/roj/tests/cli/jira_program.rs` are what the same program said to the same two servers, or to a port where nothing listens.
