import assert from "node:assert";
import { buildQuery, buildSearchBody, extractAiSearchBody, opNeedsValue } from "../src/dsl.ts";

const types = { amount: "double", status: "keyword", created_at: "date" };

assert.deepEqual(buildQuery([{ field: "status", op: "=", value: "paid" }], types), {
  bool: { must: [{ term: { status: "paid" } }] },
});
assert.deepEqual(buildQuery([{ field: "status", op: "!=", value: "paid" }], types), {
  bool: { must_not: [{ term: { status: "paid" } }] },
});
assert.deepEqual(buildQuery([{ field: "status", op: "contains", value: "ai" }], types), {
  bool: { must: [{ wildcard: { status: { value: "*ai*" } } }] },
});
assert.deepEqual(buildQuery([{ field: "status", op: "starts with", value: "p" }], types), {
  bool: { must: [{ prefix: { status: "p" } }] },
});
assert.deepEqual(buildQuery([{ field: "amount", op: ">", value: "100" }], types), {
  bool: { must: [{ range: { amount: { gt: 100 } } }] },
});
assert.deepEqual(buildQuery([{ field: "amount", op: "<", value: "50.5" }], types), {
  bool: { must: [{ range: { amount: { lt: 50.5 } } }] },
});
assert.deepEqual(buildQuery([{ field: "amount", op: ">=", value: "10" }], types), {
  bool: { must: [{ range: { amount: { gte: 10 } } }] },
});
assert.deepEqual(buildQuery([{ field: "amount", op: "<=", value: "9" }], types), {
  bool: { must: [{ range: { amount: { lte: 9 } } }] },
});
assert.deepEqual(buildQuery([{ field: "remark", op: "exists", value: "" }], types), {
  bool: { must: [{ exists: { field: "remark" } }] },
});
assert.deepEqual(buildQuery([{ field: "remark", op: "not exists", value: "" }], types), {
  bool: { must_not: [{ exists: { field: "remark" } }] },
});
assert.deepEqual(buildQuery([], types), { match_all: {} });
// combined AND + blank rows ignored
assert.deepEqual(
  buildQuery(
    [
      { field: "status", op: "=", value: "paid" },
      { field: "status", op: "=", value: "" },
      { field: "remark", op: "not exists", value: "" },
    ],
    types
  ),
  { bool: { must: [{ term: { status: "paid" } }], must_not: [{ exists: { field: "remark" } }] } }
);
const body = buildSearchBody([{ field: "status", op: "=", value: "paid" }], types, "created_at", "desc", 40, 20);
assert.deepEqual(body, {
  query: { bool: { must: [{ term: { status: "paid" } }] } },
  from: 40,
  size: 20,
  sort: [{ created_at: { order: "desc" } }],
});

// AND connector (explicit) flattens into must
assert.deepEqual(
  buildQuery(
    [
      { conn: "AND", field: "status", op: "=", value: "paid" },
      { conn: "AND", field: "amount", op: ">", value: "10" },
    ],
    types
  ),
  { bool: { must: [{ term: { status: "paid" } }, { range: { amount: { gt: 10 } } }] } }
);
// OR connector -> should + minimum_should_match
assert.deepEqual(
  buildQuery(
    [
      { conn: "AND", field: "status", op: "=", value: "paid" },
      { conn: "OR", field: "status", op: "=", value: "open" },
    ],
    types
  ),
  {
    bool: {
      should: [{ term: { status: "paid" } }, { term: { status: "open" } }],
      minimum_should_match: 1,
    },
  }
);
// NOT connector negates a clause; single row becomes must_not
assert.deepEqual(buildQuery([{ conn: "NOT", field: "status", op: "=", value: "paid" }], types), {
  bool: { must_not: [{ term: { status: "paid" } }] },
});
assert.deepEqual(
  buildQuery(
    [
      { conn: "AND", field: "status", op: "=", value: "paid" },
      { conn: "NOT", field: "amount", op: ">", value: "100" },
      { conn: "AND", field: "remark", op: "exists", value: "" },
    ],
    types
  ),
  {
    bool: {
      must: [{ term: { status: "paid" } }, { exists: { field: "remark" } }],
      must_not: [{ range: { amount: { gt: 100 } } }],
    },
  }
);
// AND binds tighter than OR: (A AND B) OR C
assert.deepEqual(
  buildQuery(
    [
      { conn: "AND", field: "status", op: "=", value: "paid" },
      { conn: "AND", field: "amount", op: ">", value: "10" },
      { conn: "OR", field: "status", op: "=", value: "open" },
    ],
    types
  ),
  {
    bool: {
      should: [
        { bool: { must: [{ term: { status: "paid" } }, { range: { amount: { gt: 10 } } }] } },
        { term: { status: "open" } },
      ],
      minimum_should_match: 1,
    },
  }
);
// A OR (B AND C)
assert.deepEqual(
  buildQuery(
    [
      { conn: "AND", field: "status", op: "=", value: "paid" },
      { conn: "OR", field: "amount", op: ">", value: "10" },
      { conn: "AND", field: "remark", op: "exists", value: "" },
    ],
    types
  ),
  {
    bool: {
      should: [
        { term: { status: "paid" } },
        { bool: { must: [{ range: { amount: { gt: 10 } } }, { exists: { field: "remark" } }] } },
      ],
      minimum_should_match: 1,
    },
  }
);
// A OR (negated clause) via OR + "not exists"
assert.deepEqual(
  buildQuery(
    [
      { conn: "AND", field: "status", op: "=", value: "paid" },
      { conn: "OR", field: "remark", op: "not exists", value: "" },
    ],
    types
  ),
  {
    bool: {
      should: [{ term: { status: "paid" } }, { bool: { must_not: [{ exists: { field: "remark" } }] } }],
      minimum_should_match: 1,
    },
  }
);
// A OR (B AND NOT C)
assert.deepEqual(
  buildQuery(
    [
      { conn: "AND", field: "status", op: "=", value: "paid" },
      { conn: "OR", field: "amount", op: ">", value: "10" },
      { conn: "NOT", field: "remark", op: "exists", value: "" },
    ],
    types
  ),
  {
    bool: {
      should: [
        { term: { status: "paid" } },
        { bool: { must: [{ range: { amount: { gt: 10 } } }], must_not: [{ exists: { field: "remark" } }] } },
      ],
      minimum_should_match: 1,
    },
  }
);
// NOT + != cancels out
assert.deepEqual(buildQuery([{ conn: "NOT", field: "status", op: "!=", value: "paid" }], types), {
  bool: { must: [{ term: { status: "paid" } }] },
});
assert.equal(opNeedsValue("exists"), false);
assert.equal(opNeedsValue("not exists"), false);
assert.equal(opNeedsValue("="), true);
// AI output extraction
assert.deepEqual(
  extractAiSearchBody('说明文字\n```json\n{"query":{"match_all":{}},"size":5,"sort":[{"a":"asc"}]}\n```\n更多说明'),
  { query: { match_all: {} }, size: 5, sort: [{ a: "asc" }] }
);
// aggregation body inclusion
assert.deepEqual(
  buildSearchBody(
    [{ field: "status", op: "=", value: "paid" }],
    types,
    "",
    "desc",
    0,
    20,
    { by_status: { terms: { field: "status", size: 10 } } }
  ),
  {
    query: { bool: { must: [{ term: { status: "paid" } }] } },
    from: 0,
    size: 20,
    aggs: { by_status: { terms: { field: "status", size: 10 } } },
  }
);
assert.equal("aggs" in buildSearchBody([], types, "", "desc", 0, 20, {}), false);
assert.deepEqual(extractAiSearchBody('{"term":{"status":"paid"}}'), {
  query: { term: { status: "paid" } },
});
assert.deepEqual(
  extractAiSearchBody('前面 {"bool":{"must":[{"term":{"a":1}}]}} 后面'),
  { query: { bool: { must: [{ term: { a: 1 } }] } } }
);
assert.equal(extractAiSearchBody("没有 JSON 输出"), null);
console.log("dsl.ts: all assertions passed");
