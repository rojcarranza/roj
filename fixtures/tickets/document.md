With core `@org.hibernate.annotations.Audited`, clearing a unidirectional `@OneToMany` and adding a child before the next flush can make the audit log lose children that still belong to the parent.

The foreign key is non-nullable and `orphanRemoval` is false. Hibernate cannot clear the foreign key and does not delete the children. A fresh session therefore still finds the original children. When there is also an insertion in the same flush, the audit log treats the in-memory removals as if they had been written to the database.

## Reproducer

```java
@Audited
@Entity(name = "Parent")
static class Parent {
    @Id int id;

    @OneToMany(cascade = CascadeType.ALL)
    @JoinColumn(name = "parent_id", nullable = false)
    List<Child> children = new ArrayList<>();
}

@Audited
@Entity(name = "Child")
static class Child {
    @Id int id;

    Child() {}

    Child(int id) {
        this.id = id;
    }
}
```

Persist a parent with two children and commit. In a second transaction, clear the collection and add a third child without an intervening flush.

```java
scope.inTransaction( session -> {
    var parent = new Parent();
    parent.id = 10;
    parent.children.add( new Child( 1 ) );
    parent.children.add( new Child( 2 ) );
    session.persist( parent );
} );

scope.inTransaction( session -> {
    var parent = session.find( Parent.class, 10 );
    parent.children.clear();
    parent.children.add( new Child( 3 ) );
} );
```

Compare the child IDs returned by `session.find( Parent.class, 10 )` in a fresh session with those returned by `AuditLog.find( Parent.class, 10, revision )` at the latest parent changeset. IDs below are sorted.

| Second transaction | Fresh session | Audit log |
| --- | --- | --- |
| Clear, then add 3 | [1, 2, 3] | [3] |
| Remove only 1, then add 3 | [1, 2, 3] | [2, 3] |
| Clear, flush, then add 3 | [1, 2, 3] | [1, 2, 3] |

**Expected behavior** is for the audit log to show all three children in each case. An insertion should not cause the audit log to record a deletion for a membership that remains in the database.

## Environment

Reproduced on H2 with Hibernate ORM 8.1.0-SNAPSHOT at [17dc74f2485](https://github.com/hibernate/hibernate-orm/commit/17dc74f248570c0f9f0b5d1c34f44337071f8ca0), with both flush queues (`graph` and `legacy`) and both audit strategies (`DEFAULT` and `VALIDITY`).

Related to [HHH-21304](https://hibernate.atlassian.net/browse/HHH-21304), which covers missing deletion records when membership actually ends. In this case the parent survives and the foreign key still points to it.
