import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const MAP_DIR = resolve(dirname(fileURLToPath(import.meta.url)), '..');
export const REPO_ROOT = resolve(MAP_DIR, '..', '..');

const NODE_FACT_LISTS = [
  'responsibility', 'scope', 'inputs', 'outputs', 'api', 'state', 'internals',
  'execution', 'flow', 'dependencies', 'failures', 'tests', 'rationale',
];
const EDGE_FACTS = ['data', 'direction', 'protocol', 'trigger', 'failure'];
const PLATFORMS = ['linux', 'windows'];

export const citeList = (cite) => (cite === undefined ? [] : [].concat(cite));

export function loadModel(mapDir = MAP_DIR) {
  const read = (name) => JSON.parse(readFileSync(join(mapDir, 'model', name), 'utf8'));
  const nodeFiles = readdirSync(join(mapDir, 'model'))
    .filter((name) => /^nodes.*\.json$/.test(name))
    .sort();
  return {
    ...read('meta.json'),
    nodes: nodeFiles.flatMap(read),
    edges: read('edges.json'),
    flows: read('flows.json'),
    citations: read('citations.json'),
  };
}

const indentOf = (line) => line.length - line.trimStart().length;

// Index of the line on which `needle` (which may span lines) starts, at or after `begin`.
function findLines(lines, needle, begin) {
  const text = lines.slice(begin).join('\n') + '\n';
  const found = [];
  for (let at = text.indexOf(needle); at !== -1; at = text.indexOf(needle, at + 1)) {
    found.push(begin + text.slice(0, at).split('\n').length - 1);
  }
  return found;
}

function blockEnd(lines, start) {
  const first = lines[start].trimEnd();
  if (/[;,]$/.test(first)) return start;
  const braces = (first.match(/\{/g) ?? []).length;
  if (braces > 0 && braces === (first.match(/\}/g) ?? []).length) return start;
  const indent = indentOf(lines[start]);
  for (let i = start + 1; i < lines.length; i++) {
    const trimmed = lines[i].trim();
    if (!trimmed) continue;
    if (indentOf(lines[i]) === indent && /^(\}|\]|end\b)/.test(trimmed)) return i;
    if (indentOf(lines[i]) < indent) break;
  }
  throw new Error('cannot find the end of the block; add "to" or "line": true');
}

/** Resolve one anchor-based citation to a 1-based line range in the current source. */
export function resolveCitation(spec, text) {
  const lines = text.replace(/\n$/, '').split('\n');
  let start = 0;
  let end = lines.length - 1;
  if (!spec.file) {
    let begin = 0;
    if (spec.after) {
      const scope = findLines(lines, spec.after, 0);
      if (scope.length !== 1) throw new Error(`"after" anchor matched ${scope.length} times`);
      begin = scope[0];
    }
    if (!spec.from) throw new Error('needs "from" or "file": true');
    const hits = findLines(lines, spec.from, begin);
    if (hits.length === 0) throw new Error(`anchor not found: ${JSON.stringify(spec.from)}`);
    if (hits.length > 1 && !spec.after) {
      throw new Error(`ambiguous anchor ${JSON.stringify(spec.from)} (${hits.length} matches); add "after"`);
    }
    start = hits[0];
    if (spec.to) {
      const stops = findLines(lines, spec.to, start);
      if (stops.length === 0) throw new Error(`end anchor not found: ${JSON.stringify(spec.to)}`);
      end = stops[0] + spec.to.split('\n').length - 1;
    } else {
      end = spec.line ? start : blockEnd(lines, start);
    }
  }
  const code = lines.slice(start, end + 1).map((line) => line.trimEnd()).join('\n');
  const range = start === end ? `${start + 1}` : `${start + 1}-${end + 1}`;
  return {
    path: spec.path,
    symbol: spec.symbol,
    start: start + 1,
    end: end + 1,
    ref: `${spec.path}:${range} — ${spec.symbol}`,
    code,
    hash: createHash('sha256').update(code).digest('hex').slice(0, 16),
  };
}

export function resolveCitations(citations, root = REPO_ROOT) {
  const resolved = {};
  const errors = [];
  for (const [id, spec] of Object.entries(citations)) {
    try {
      const path = join(root, spec.path);
      if (!existsSync(path)) throw new Error(`file not found: ${spec.path}`);
      resolved[id] = resolveCitation(spec, readFileSync(path, 'utf8'));
    } catch (error) {
      errors.push(`citation ${id}: ${error.message}`);
    }
  }
  return { resolved, errors };
}

/** Every fact in a node or edge, with the field that holds it. */
export function factsOf(item) {
  const facts = [];
  for (const field of ['summary', ...NODE_FACT_LISTS, ...EDGE_FACTS]) {
    const value = item[field];
    if (value === undefined) continue;
    // Edge "tests" are plain citation ids rather than facts.
    for (const fact of [].concat(value)) {
      if (typeof fact !== 'string') facts.push({ field, ...fact });
    }
  }
  return facts;
}

export function checkStructure(model) {
  const errors = [];
  const used = new Set();
  const nodes = new Map();
  const unique = (ids, kind) => {
    const seen = new Set();
    for (const id of ids) {
      if (seen.has(id)) errors.push(`duplicate ${kind} id: ${id}`);
      seen.add(id);
    }
  };
  unique(model.nodes.map((n) => n.id), 'node');
  unique(model.edges.map((e) => e.id), 'edge');
  unique(model.flows.map((f) => f.id), 'flow');
  for (const node of model.nodes) nodes.set(node.id, node);

  const cite = (where, ids) => {
    for (const id of ids) {
      used.add(id);
      if (!Object.hasOwn(model.citations, id)) errors.push(`${where}: unknown citation ${id}`);
    }
  };
  const checkFacts = (where, item) => {
    for (const fact of factsOf(item)) {
      if (!fact.text) errors.push(`${where}.${fact.field}: fact without text`);
      const ids = citeList(fact.cite);
      if (ids.length === 0) errors.push(`${where}.${fact.field}: fact without citation (move it to "inferred")`);
      cite(`${where}.${fact.field}`, ids);
    }
  };

  const positions = new Set();
  for (const node of model.nodes) {
    const where = `node ${node.id}`;
    if (!node.name) errors.push(`${where}: missing name`);
    if (!node.summary) errors.push(`${where}: missing summary`);
    if (!Object.hasOwn(model.kinds, node.kind)) errors.push(`${where}: unknown kind ${node.kind}`);
    if (!Object.hasOwn(model.boundaries, node.boundary)) errors.push(`${where}: unknown boundary ${node.boundary}`);
    if (!node.platforms?.length || node.platforms.some((p) => !PLATFORMS.includes(p))) {
      errors.push(`${where}: platforms must list linux and/or windows`);
    }
    if (typeof node.linuxOnly !== 'boolean') errors.push(`${where}: linuxOnly must be true or false`);
    if (node.parent === null) {
      if (!Number.isInteger(node.col) || !Number.isInteger(node.row)) {
        errors.push(`${where}: top-level nodes need integer col and row`);
      } else {
        const key = `${node.col},${node.row}`;
        if (positions.has(key)) errors.push(`${where}: position ${key} already used`);
        positions.add(key);
      }
    } else {
      const seen = new Set([node.id]);
      for (let parent = node.parent; parent !== null; parent = nodes.get(parent).parent) {
        if (!nodes.has(parent)) { errors.push(`${where}: unknown parent ${parent}`); break; }
        if (seen.has(parent)) { errors.push(`${where}: parent cycle`); break; }
        seen.add(parent);
      }
    }
    checkFacts(where, node);
  }
  for (const edge of model.edges) {
    const where = `edge ${edge.id}`;
    for (const end of [edge.from, edge.to]) {
      if (!nodes.has(end)) errors.push(`${where}: unknown node ${end}`);
    }
    if (!Object.hasOwn(model.edgeKinds, edge.kind)) errors.push(`${where}: unknown kind ${edge.kind}`);
    if (!edge.label) errors.push(`${where}: missing label`);
    for (const field of EDGE_FACTS) {
      if (!edge[field]) errors.push(`${where}: missing ${field}`);
    }
    checkFacts(where, edge);
    cite(`${where}.tests`, edge.tests ?? []);
  }
  for (const flow of model.flows) {
    const where = `flow ${flow.id}`;
    for (const id of flow.nodes) {
      if (!nodes.has(id)) errors.push(`${where}: unknown node ${id}`);
    }
    for (const step of flow.steps) {
      for (const end of [step.from, step.to]) {
        if (!nodes.has(end)) errors.push(`${where}: unknown node ${end}`);
      }
      if (citeList(step.cite).length === 0) errors.push(`${where}: step without citation`);
      cite(where, citeList(step.cite));
    }
  }
  for (const id of Object.keys(model.citations)) {
    if (!used.has(id)) errors.push(`citation ${id}: never used`);
  }
  return errors;
}

function filesUnder(root, path) {
  const absolute = join(root, path);
  if (!existsSync(absolute)) return [];
  if (!statSync(absolute).isDirectory()) return [path];
  return readdirSync(absolute).flatMap((name) =>
    name === '__pycache__' ? [] : filesUnder(root, `${path}/${name}`));
}

/** Source files that no citation mentions: a new module the map does not know about. */
export function uncovered(model, root = REPO_ROOT) {
  const cited = new Set(Object.values(model.citations).map((c) => c.path));
  return model.coverage.flatMap((path) => filesUnder(root, path)).filter((file) => !cited.has(file));
}

export function staleness(resolved, lock) {
  const errors = [];
  for (const [id, citation] of Object.entries(resolved)) {
    if (!lock[id]) errors.push(`citation ${id}: not reviewed yet (${citation.ref})`);
    else if (lock[id] !== citation.hash) errors.push(`citation ${id}: cited code changed (${citation.ref})`);
  }
  for (const id of Object.keys(lock)) {
    if (!Object.hasOwn(resolved, id)) errors.push(`lock entry ${id}: no such citation`);
  }
  return errors;
}
