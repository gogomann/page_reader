import {describe,it,expect} from 'vitest';
import {compactText} from './compactText';
import {byteOffset} from './textNavigation';
describe('Kompakte Anzeige mit Originalankern',()=>{
 it('hides long and boundary blank runs without changing the source or Unicode selection',()=>{
  const original='\n\nÄpfel\r\n\r\n\r\n\r\n😀 Ende\n\n\n';const compact=compactText(original);expect(compact.text).toBe('Äpfel\n\n😀 Ende');
  const from=compact.toOriginal(compact.text.indexOf('😀')),to=compact.toOriginal(compact.text.length);
  expect(original.slice(from,to)).toBe('😀 Ende');expect(byteOffset(original,from)).toBe(new TextEncoder().encode(original.slice(0,original.indexOf('😀'))).length);
  expect(compact.toDisplay(from)).toBe(compact.text.indexOf('😀'));expect(original).toContain('\r\n\r\n\r\n\r\n');
 });
 it('keeps ordinary paragraph spacing, indentation and full UTF-16/UTF-8 boundaries',()=>{const original='  Äpfel\n\n😀 Ende';const compact=compactText(original);expect(compact.text).toBe(original);for(let i=0;i<=original.length;i++){expect(compact.toOriginal(i)).toBe(i);expect(compact.toDisplay(i)).toBe(i);}});
 it('handles empty blocks without fabricating text',()=>{for(const original of ['','\n\n\n','\r\n\r\n']){const compact=compactText(original);expect(compact.text).toBe('');expect(compact.toOriginal(0)).toBeLessThanOrEqual(original.length);}});
});
