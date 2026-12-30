import test from 'node:test';
import assert from 'node:assert/strict';
import '../ui/nav.js';

const model = {
  nodes: [
    { id: 'root', name: 'Root', parent: null, platforms: ['linux'], linuxOnly: false, boundary: 'daemon' },
    { id: 'a', name: 'A', parent: 'root', platforms: ['linux'], linuxOnly: true, boundary: 'daemon', crate: 'one' },
    { id: 'aa', name: 'A child', parent: 'a', platforms: ['linux'], linuxOnly: true, boundary: 'daemon', crate: 'one',
      summary: { text: 'Child summary', cite: 'c3' } },
    { id: 'b', name: 'B', parent: 'root', platforms: ['windows'], linuxOnly: false, boundary: 'client', crate: 'two' },
    { id: 'outside', name: 'Outside', parent: null, platforms: ['linux'], linuxOnly: false, boundary: 'external' },
  ],
  edges: [
    { id: 'one', from: 'aa', to: 'outside', kind: 'call', label: 'first',
      data: { text: 'Edge payload', cite: 'c2' }, tests: ['c4'] },
    { id: 'two', from: 'a', to: 'outside', kind: 'socket', label: 'second' },
    { id: 'three', from: 'outside', to: 'aa', kind: 'dbus', label: 'return' },
    { id: 'loop', from: 'aa', to: 'a', kind: 'call', label: 'internal' },
    { id: 'dangling', from: 'b', to: 'outside', kind: 'call', label: 'hidden' },
    { id: 'filtered-endpoint', from: 'b', to: 'a', kind: 'call', label: 'filtered' },
  ],
  flows: [{ id: 'flow', nodes: ['a'], steps: [{ from: 'aa', to: 'outside', cite: 'c1' }] }],
  citations: {
    c1: { path: 'src/thing.rs', symbol: 'do_thing', ref: 'src/thing.rs:1-2 — do_thing' },
    c2: { path: 'src/edge.rs', symbol: 'send_edge', ref: 'src/edge.rs:3-4 — send_edge' },
    c3: { path: 'src/summary.rs', symbol: 'summarize', ref: 'src/summary.rs:5 — summarize' },
    c4: { path: 'tests/edge.rs', symbol: 'test_edge', ref: 'tests/edge.rs:1 — test_edge' },
  },
};

test('lifts, aggregates, and hides edges as modules collapse or expand', () => {
  const collapsed = ArchNav.visibleEdges(model, { level: 'overview', expanded: [] });
  const lifted = collapsed.find((group) => group.edges.some((edge) => edge.id === 'one'));
  assert.deepEqual(lifted.edges.map((edge) => edge.id).sort(), ['dangling', 'one', 'three', 'two']);
  assert.equal(collapsed.some((group) => group.edges.some((edge) => edge.id === 'loop')), false);
  assert.equal(collapsed.some((group) => group.edges.some((edge) => edge.id === 'dangling')), true);

  const expanded = ArchNav.visibleEdges(model, { level: 'overview', expanded: ['root', 'a'] });
  assert.ok(expanded.some((group) => group.edges.some((edge) => edge.id === 'one') &&
    group.from === 'aa'));
  assert.equal(expanded.some((group) => group.edges.some((edge) => edge.id === 'loop')), true);
});

test('breadcrumbs and level transitions follow selected-node ancestry', () => {
  const state = { level: 'implementation', selectedId: 'aa', expanded: ['root', 'a'] };
  assert.deepEqual(ArchNav.breadcrumbs(model, state).map((crumb) => crumb.label),
    ['System overview', 'Root', 'A', 'A child', 'Implementation']);
  assert.deepEqual(ArchNav.navigateTo(state, 'module', 'a', 'a'),
    { ...state, level: 'module', focusId: 'a', selectedId: 'a', selectedEdge: null });
});

test('module focus stays fixed when node or edge selection changes', () => {
  const moduleState = ArchNav.navigateTo(
    { level: 'overview', focusId: null, selectedId: 'root', expanded: ['root'] },
    'module', 'root', 'root',
  );
  const childSelected = ArchNav.selectNode(moduleState, 'aa');
  const edgeSelected = ArchNav.selectEdge(childSelected, 'one');
  const closed = ArchNav.closeSelection(edgeSelected);
  assert.equal(childSelected.focusId, 'root');
  assert.equal(childSelected.selectedId, 'aa');
  assert.equal(edgeSelected.focusId, 'root');
  assert.equal(edgeSelected.selectedId, 'aa');
  assert.equal(closed.level, 'module');
  assert.equal(closed.focusId, 'root');
  assert.equal(closed.selectedId, null);
  assert.deepEqual(ArchNav.visibleNodes(model, childSelected).map((node) => node.id).sort(),
    ['a', 'b', 'outside', 'root']);
});

test('search resolves files and symbols to a node and expands its ancestors', () => {
  const results = ArchNav.search(model, 'thing.rs');
  const selected = ArchNav.selectSearchResult(model, {
    level: 'module', focusId: 'root', selectedId: 'root', expanded: [],
    filters: { crate: 'missing', platform: '', boundary: '', linuxOnly: 'all' },
  },
    results[0]);
  assert.equal(selected.state.selectedId, 'aa');
  assert.equal(selected.state.focusId, null);
  assert.deepEqual(selected.state.expanded.sort(), ['a', 'root']);
  assert.deepEqual(selected.state.filters, { crate: '', platform: '', boundary: '', linuxOnly: 'all' });
  assert.equal(selected.citationId, 'c1');
  assert.equal(ArchNav.search(model, 'edge.rs').find((hit) => hit.citationId === 'c2').nodeId, 'aa');
  assert.equal(ArchNav.search(model, 'summary.rs').find((hit) => hit.citationId === 'c3').nodeId, 'aa');
  assert.equal(ArchNav.search(model, 'tests/edge.rs').find((hit) => hit.citationId === 'c4').nodeId, 'aa');
});

test('filters retain matching ancestors and remove edges to filtered nodes', () => {
  const state = { level: 'overview', expanded: ['root', 'a'], filters: { crate: 'one' } };
  assert.deepEqual(ArchNav.visibleNodes(model, state).map((node) => node.id).sort(), ['a', 'aa', 'root']);
  assert.deepEqual(ArchNav.visibleEdges(model, state).flatMap((group) => group.edges.map((edge) => edge.id)), ['loop']);
  assert.equal(ArchNav.hiddenCount(model, state), 2);
});

test('incoming and outgoing classification includes collapsed descendants', () => {
  const outgoing = model.edges.find((edge) => edge.id === 'one');
  const incoming = model.edges.find((edge) => edge.id === 'three');
  assert.equal(ArchNav.relationClass(model, outgoing, 'a'), 'outgoing');
  assert.equal(ArchNav.relationClass(model, incoming, 'a'), 'incoming');
});

test('implementation flows match steps touching the node or descendants only', () => {
  const startup = { steps: [{ from: 'root', to: 'outside' }] };
  const childFlow = { steps: [{ from: 'aa', to: 'outside' }] };
  assert.equal(ArchNav.flowMatchesNode(model, startup, 'aa'), false);
  assert.equal(ArchNav.flowMatchesNode(model, childFlow, 'a'), true);
});

test('card border endpoint geometry intersects each rectangular edge', () => {
  assert.deepEqual(ArchNav.cardBorderPoint({ x: 0, y: 0 }, { x: 100, y: 0 }, 20, 10),
    { x: 10, y: 0 });
  assert.deepEqual(ArchNav.cardBorderPoint({ x: 100, y: 0 }, { x: 0, y: 0 }, 20, 10),
    { x: 90, y: 0 });
  assert.deepEqual(ArchNav.cardBorderPoint({ x: 0, y: 0 }, { x: 100, y: 100 }, 20, 10),
    { x: 5, y: 5 });
});

test('hash round-trips view root separately from selection and supports legacy module hashes', () => {
  const state = { level: 'implementation', focusId: 'aa', selectedId: 'a', expanded: ['a', 'root'] };
  assert.deepEqual(ArchNav.parseHash(ArchNav.serializeHash(state), model), {
    level: 'implementation', focusId: 'aa', selectedId: 'a', selectedEdge: null, expanded: ['a', 'root'],
  });
  assert.deepEqual(ArchNav.parseHash('#level=module&selected=missing', model), {
    level: 'overview', focusId: null, selectedId: null, selectedEdge: null, expanded: [],
  });
  assert.deepEqual(ArchNav.parseHash('#level=module&selected=a', model), {
    level: 'module', focusId: 'a', selectedId: 'a', selectedEdge: null, expanded: [],
  });
  assert.deepEqual(ArchNav.parseHash(ArchNav.serializeHash({
    level: 'module', focusId: 'a', selectedId: 'aa', selectedEdge: 'one', expanded: ['root'],
  }), model), {
    level: 'module', focusId: 'a', selectedId: 'aa', selectedEdge: 'one', expanded: ['root'],
  });
});
