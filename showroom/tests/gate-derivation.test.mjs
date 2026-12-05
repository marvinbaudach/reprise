import assert from 'node:assert/strict';
import { test } from 'node:test';

import { parseGateNames } from '../vite.config.ts';

test('show-19 gate derivation accepts shell layout but rejects an uncertain count', () => {
  const script = `
# gate "Commented out"
  gate 'Indented single quote' -- true
gate "Double quote" -- true
`;
  assert.deepEqual(parseGateNames(script, 'fixture.sh'), ['Indented single quote', 'Double quote']);
  assert.throws(
    () => parseGateNames('  gate Unquoted -- true\n', 'fixture.sh'),
    /parsed 0 of 1 gate invocations/,
  );
  assert.throws(
    () => parseGateNames('gate "Same" -- true\ngate \'Same\' -- true\n', 'fixture.sh'),
    /duplicate merge gate names.*Same/,
  );
});
