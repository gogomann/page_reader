import {describe,expect,it} from 'vitest';
import {applySpeakerAssignments,buildFigureScript,buildFigureScriptLlmTasks,editFigureScriptText,locateFigureScriptBlocks} from './figureScript';

describe('figure script',()=>{
 it('keeps marked scripts and uncertainty visible',()=>{
  const result=buildFigureScript('[Anna]\nHallo.\n\n[Tom?]\nKommst du?\n\n[?]\nVielleicht.');
  expect(result.blocks.map(b=>[b.speaker,b.confidence])).toEqual([['Anna','certain'],['Tom','suggested'],['?','open']]);
  expect(result.figures).toContain('Anna');
 });
 it('separates narration and direct speech without inventing a speaker',()=>{
  const result=buildFigureScript('Anna sagte: „Guten Morgen.“ Danach ging sie.',['Anna']);
  expect(result.blocks.map(b=>b.speaker)).toEqual(['Erzähler','Anna','Erzähler']);
  expect(result.blocks.map(b=>b.text).join(' ')).toContain('Guten Morgen');
  expect(applySpeakerAssignments(result.blocks,[{id:result.blocks[1]!.id,speaker:'Maria'}])[1]).toMatchObject({speaker:'Maria',confidence:'suggested'});
 });
 it('builds a contextual LLM task sheet even when rules call every row certain',()=>{
  const result=buildFigureScript('Der Abend begann. Daniel sagte leise Hallo.');
  const tasks=buildFigureScriptLlmTasks(result.blocks,['Erzähler']);
  expect(tasks).toEqual([expect.objectContaining({currentSpeaker:'Erzähler',confidence:'certain',candidates:['Daniel']})]);
  expect(applySpeakerAssignments(result.blocks,[{id:result.blocks[0]!.id,speaker:'Erzähler'}])[0]!.confidence).toBe('certain');
 });
 it('changes only the exact script block text and removes its adjacent speaker marker on deletion',()=>{
  const source='Vorspann.\n\n[Anna]\nHallo Welt.\n\n[Tom]\nAntwort.';
  const blocks=buildFigureScript(source).blocks;
  expect(locateFigureScriptBlocks(source,blocks).map(range=>source.slice(range.from,range.to))).toEqual(blocks.map(block=>block.text));
  expect(editFigureScriptText(source,blocks,blocks[1]!.id,'Hallo zusammen.')).toBe('Vorspann.\n\n[Anna]\nHallo zusammen.\n\n[Tom]\nAntwort.');
  expect(editFigureScriptText(source,blocks,blocks[1]!.id,null)).toBe('Vorspann.\n\n[Tom]\nAntwort.');
 });
});
