import {mount} from '@vue/test-utils';
import {describe,it,expect} from 'vitest';
import {bookMap} from './bookMap';
import BookMap from './BookMap.vue';
import type {SpeechBlock} from './types';
const blocks:SpeechBlock[]=Array.from({length:60},(_,i)=>({id:`b${i}`,startByte:i*10,endByte:(i+1)*10,text:'Absatz.\n\n\n',characterId:null,direction:'',pace:1,pauseMs:0,reviewRequired:false}));
describe('Ganzes Buch als Textminiatur',()=>{
 it('includes all paragraphs beyond the former fifty-block page, with structural divider anchors',()=>{const map=bookMap(blocks,[{label:'Kapitel 2',startByte:500,endByte:600}]);expect(map.path.match(/M8/g)).toHaveLength(60);expect(map.dividers).toHaveLength(1);expect(map.blockAt(map.height)?.id).toBe('b59');expect(map.dividers[0]).toBeGreaterThan(map.yAt(100));});
 it('navigates the whole book by keyboard and targets a text position when clicked',async()=>{const wrapper=mount(BookMap,{props:{blocks,sections:[],selectedId:'b0',visible:{start:0,end:10},disabled:false}});await wrapper.get('svg').trigger('keydown',{key:'End'});expect(wrapper.emitted('choose')![0]).toEqual([blocks[59]]);Object.defineProperty(wrapper.get('svg').element,'getBoundingClientRect',{value:()=>({top:0,height:600})});await wrapper.get('svg').trigger('click',{clientY:595});expect((wrapper.emitted('navigate')![0]![0] as {offset:number}).offset).toBeGreaterThan(500);expect(wrapper.text()).not.toContain('Absatz.');expect(wrapper.findAll('button')).toHaveLength(0);wrapper.unmount();});
 it('jumps from the additional chapter selector to the matching block',async()=>{const wrapper=mount(BookMap,{props:{blocks,sections:[{label:'Kapitel 2',startByte:500,endByte:600}],sectionKind:'chapters',selectedId:'b0',visible:{start:0,end:10},disabled:false}});await wrapper.get('[aria-label="Kapitel auswählen"]').setValue('0');expect(wrapper.emitted('navigate')).toEqual([[{block:blocks[50],offset:500}]]);});
});
