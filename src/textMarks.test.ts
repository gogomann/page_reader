import {describe,expect,it} from 'vitest';
import {errorRange,intersects} from './textMarks';
describe('Word mark ranges',()=>{
  it('underlines the error instead of its surrounding quote and preserves emoji positions',()=>{
    expect(errorRange('Grüße 👋 fehla aus Berlin','Grüße 👋 Fehler aus Berlin')).toEqual({from:9,to:14});
    expect(errorRange('Ein Testsatz ohne Komma','Ein Testsatz, ohne Komma')).toEqual({from:4,to:12});
  });
  it('keeps adjacent words separate and allows a deleted text marker',()=>{
    expect(intersects({from:0,to:3},{from:3,to:6})).toBe(false);
    expect(intersects({from:3,to:3},{from:0,to:6})).toBe(true);
  });
});
