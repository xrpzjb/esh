export type FilterOp = "=" | "!=" | "contains" | "starts with" | ">" | "<" | ">=" | "<=" | "exists" | "not exists";
export type FilterConn = "AND" | "OR" | "NOT";

export interface FilterRow {
  conn?: FilterConn;
  field: string;
  op: FilterOp;
  value: string;
}

export const FILTER_OPS: FilterOp[] = ["=", "!=", "contains", "starts with", ">", "<", ">=", "<=", "exists", "not exists"];
export const FILTER_CONNS: FilterConn[] = ["AND", "OR", "NOT"];

export function opNeedsValue(op: FilterOp): boolean {
  return op !== "exists" && op !== "not exists";
}

function coerce(fieldType: string | undefined, raw: string): any {
  const v = raw.trim();
  if (fieldType && ["long", "integer", "short", "byte", "double", "float", "scaled_float", "half_float"].includes(fieldType)) {
    const n = Number(v);
    if (v !== "" && Number.isFinite(n)) return n;
  }
  if (fieldType === "boolean") {
    if (v === "true") return true;
    if (v === "false") return false;
  }
  return raw;
}

function rangeKey(op: string): string {
  switch (op) {
    case ">":
      return "gt";
    case "<":
      return "lt";
    case ">=":
      return "gte";
    default:
      return "lte";
  }
}

interface FilterTerm {
  conn: "AND" | "OR";
  negated: boolean;
  clause: any;
}

function rowClause(f: FilterRow, ft: string | undefined): { clause: any; negated: boolean } | null {
  switch (f.op) {
    case "=":
      return { clause: { term: { [f.field]: coerce(ft, f.value) } }, negated: false };
    case "!=":
      return { clause: { term: { [f.field]: coerce(ft, f.value) } }, negated: true };
    case "contains":
      return { clause: { wildcard: { [f.field]: { value: `*${f.value}*` } } }, negated: false };
    case "starts with":
      return { clause: { prefix: { [f.field]: f.value } }, negated: false };
    case ">":
    case "<":
    case ">=":
    case "<=":
      return {
        clause: { range: { [f.field]: { [rangeKey(f.op)]: coerce(ft, f.value) } } },
        negated: false,
      };
    case "exists":
      return { clause: { exists: { field: f.field } }, negated: false };
    case "not exists":
      return { clause: { exists: { field: f.field } }, negated: true };
    default:
      return null;
  }
}

function renderGroup(group: FilterTerm[]): any {
  if (group.length === 1) {
    const t = group[0];
    return t.negated ? { bool: { must_not: [t.clause] } } : t.clause;
  }
  const must: any[] = [];
  const must_not: any[] = [];
  for (const t of group) {
    if (t.negated) must_not.push(t.clause);
    else must.push(t.clause);
  }
  const bool: any = {};
  if (must.length) bool.must = must;
  if (must_not.length) bool.must_not = must_not;
  return { bool };
}

export function buildQuery(filters: FilterRow[], fieldTypes: Record<string, string>): any {
  const terms: FilterTerm[] = [];
  for (const f of filters) {
    if (!f.field) continue;
    if (opNeedsValue(f.op) && f.value === "") continue;
    const c = rowClause(f, fieldTypes[f.field]);
    if (!c) continue;
    const conn = f.conn || "AND";
    const negated = c.negated !== (conn === "NOT");
    terms.push({ conn: conn === "OR" ? "OR" : "AND", negated, clause: c.clause });
  }
  if (terms.length === 0) return { match_all: {} };

  // AND binds tighter than OR: split into AND-groups separated by OR connectors.
  const groups: FilterTerm[][] = [];
  let cur: FilterTerm[] = [];
  for (const t of terms) {
    if (t.conn === "OR" && cur.length > 0) {
      groups.push(cur);
      cur = [];
    }
    cur.push(t);
  }
  if (cur.length) groups.push(cur);

  if (groups.length === 1) {
    const node = renderGroup(groups[0]);
    return node.bool ? node : { bool: { must: [node] } };
  }
  return {
    bool: {
      should: groups.map(renderGroup),
      minimum_should_match: 1,
    },
  };
}

const SEARCH_BODY_KEYS = [
  "query",
  "aggs",
  "sort",
  "size",
  "from",
  "_source",
  "highlight",
  "track_total_hits",
  "explain",
  "script_fields",
  "post_filter",
];

/** Extract a usable ES search body from AI markdown/text output. */
export function extractAiSearchBody(text: string): any | null {
  const candidates: string[] = [];
  const fenceRe = /```(?:json|JSON)?\s*([\s\S]*?)```/g;
  let m: RegExpExecArray | null;
  while ((m = fenceRe.exec(text))) candidates.push(m[1].trim());
  const n = text.length;
  for (let i = 0; i < n; i++) {
    if (text[i] !== "{") continue;
    let depth = 0;
    let inStr = false;
    let esc = false;
    for (let j = i; j < n; j++) {
      const ch = text[j];
      if (inStr) {
        if (esc) esc = false;
        else if (ch === "\\") esc = true;
        else if (ch === '"') inStr = false;
      } else if (ch === '"') {
        inStr = true;
      } else if (ch === "{") {
        depth++;
      } else if (ch === "}") {
        depth--;
        if (depth === 0) {
          candidates.push(text.slice(i, j + 1));
          i = j;
          break;
        }
      }
    }
  }
  for (const c of candidates) {
    try {
      const v = JSON.parse(c);
      if (v && typeof v === "object" && !Array.isArray(v)) {
        if (SEARCH_BODY_KEYS.some((k) => k in v)) return v;
        return { query: v };
      }
    } catch {
      // keep scanning other candidates
    }
  }
  return null;
}

export function buildSearchBody(
  filters: FilterRow[],
  fieldTypes: Record<string, string>,
  sortField: string,
  sortDir: "asc" | "desc",
  from: number,
  size: number,
  aggs?: any
): any {
  const body: any = { query: buildQuery(filters, fieldTypes), from, size };
  if (aggs && typeof aggs === "object" && !Array.isArray(aggs) && Object.keys(aggs).length) {
    body.aggs = aggs;
  }
  if (sortField) body.sort = [{ [sortField]: { order: sortDir } }];
  return body;
}
