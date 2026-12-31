Filtering a status column with `IN` sends every row back to Spark. The equivalent `OR` lets the RegionServer discard most of them.

**To reproduce**

Create a table with four regions and 64 rows per region. In each region, set `f:v` to `Y` on one row, `N` on 62 rows and leave it absent on one row. Map the row key to `k` and `f:v` to STRING column `v`. Enable column filter pushdown.

```sql
SELECT k, v FROM t WHERE v IN ('Y', 'Q');

SELECT k, v FROM t WHERE v = 'Y' OR v = 'Q';
```

**Expected** Both queries should scan the four regions and return just the matching rows to Spark.

**Actual** Both produce four rows in SQL, but the amount of data returned by HBase differs considerably.

| Predicate | Scans | Rows returned to Spark |
| --- | --- | --- |
| IN | 4 | 256 |
| OR | 4 | 4 |

For small lists we could reuse the existing equality and OR expressions where the encoding is safe. We should keep Spark's residual check and cover missing cells, NULLs and multiple versions.
