import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  checkStructure, loadModel, resolveCitation, resolveCitations, staleness, uncovered,
} from '../tools/lib.mjs';

const source = `impl A {
    fn poll(
        &mut self,
    ) -> u8 {
        if true { 1 } else { 2 }
    }
}
impl B {
    fn poll(&mut self) -> u8 {
        3
    }
}
`;
const spec = { path: 'a.rs', symbol: 'poll()', after: 'impl B {', from: 'fn poll(' };

test('an anchor resolves to the whole block, scoped by "after"', () => {
  assert.equal(resolveCitation(spec, source).ref, 'a.rs:9-11 — poll()');
  const multiline = resolveCitation({ ...spec, after: 'impl A {' }, source);
  assert.deepEqual([multiline.start, multiline.end], [2, 6]);
});

test('missing and ambiguous anchors are errors', () => {
  assert.throws(() => resolveCitation({ ...spec, after: undefined }, source), /ambiguous/);
  assert.throws(() => resolveCitation({ ...spec, from: 'fn gone(' }, source), /not found/);
});

test('moved code stays reviewed; edited code is stale', () => {
  const lock = { x: resolveCitation(spec, source).hash };
  const moved = resolveCitation(spec, `// header\n${source}`);
  assert.equal(moved.start, 10);
  assert.deepEqual(staleness({ x: moved }, lock), []);
  const edited = resolveCitation(spec, source.replace('        3', '        4'));
  assert.match(staleness({ x: edited }, lock)[0], /cited code changed/);
  assert.match(staleness({ x: edited }, {})[0], /not reviewed/);
});

test('structure check rejects uncited facts, unknown references and unused citations', () => {
  const model = loadModel();
  const [node] = model.nodes;
  node.failures = [{ text: 'no source' }, { text: 'bad source', cite: 'nope' }];
  model.edges[0].to = 'ghost';
  model.citations.orphan = spec;
  const errors = checkStructure(model).join('\n');
  assert.match(errors, /fact without citation/);
  assert.match(errors, /unknown citation nope/);
  assert.match(errors, /unknown node ghost/);
  assert.match(errors, /citation orphan: never used/);
});

test('the checked-in model is consistent with the source tree', () => {
  const model = loadModel();
  assert.deepEqual(resolveCitations(model.citations).errors, []);
  assert.deepEqual(checkStructure(model), []);
  assert.deepEqual(uncovered(model), []);
});
