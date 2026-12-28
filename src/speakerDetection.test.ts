import {describe,expect,it} from 'vitest';
import {speakerMentions} from './speakerDetection';

describe('speaker mentions',()=>{
 it('finds known labels and missing figures in dialogue and prose',()=>{
  const text='[Matt] Hallo.\n[Lea] Hi.\nJonas sagte leise: „Wartet.“\nfragte Mira. Tom ging hinaus.';
  expect(speakerMentions(text,['Matt'])).toMatchObject([
   {name:'Matt',explicit:true,known:true},
   {name:'Lea',explicit:true,known:false},
   {name:'Jonas',explicit:false,known:false},
   {name:'Mira',explicit:false,known:false},
   {name:'Tom',explicit:false,known:false},
  ]);
  expect(speakerMentions('[laughs] Das Haus ist still.',['Matt'])).toEqual([]);
 });
});
