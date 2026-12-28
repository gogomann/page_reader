import {flushPromises,mount} from '@vue/test-utils';
import {expect,it,vi} from 'vitest';
import FigureScriptWorkspace from './FigureScriptWorkspace.vue';
const mock=vi.hoisted(()=>({invoke:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke:mock.invoke}));

it('creates a conservative script, figure templates and applies the optional LLM pass',async()=>{
 let characters:any[]=[];
 mock.invoke.mockImplementation(async(cmd:string,args:any)=>{
  if(cmd==='get_figure_script')return {sourceRevision:0,currentRevision:0,stale:false,selectedView:'script',blocks:[]};
  if(cmd==='save_figure_script')return {sourceRevision:0,currentRevision:0,stale:false,selectedView:'script',blocks:args.blocks};
  if(cmd==='get_project_characters')return [...characters];
  if(cmd==='save_project_character'){characters.push({...args.character,id:`c${characters.length+1}`});return [...characters];}
  if(cmd==='get_block_workspace')throw new Error('Veraltete Blockgrenzen dürfen die Skriptumwandlung nicht sperren');
  if(cmd==='assign_script_speakers')return [{id:args.blocks[0].id,speaker:'Anna'}];
  if(cmd==='apply_figure_script_to_blocks')return {blocks:[{},{}]};
 });
 const settings={providerName:'Test',baseUrl:'http://localhost:1234/v1',model:'local',fontSize:19,lineHeight:1.9,hasApiKey:false};
 const wrapper=mount(FigureScriptWorkspace,{props:{documentId:'doc',revision:0,text:'Der Abend begann.\n\n„Hallo zusammen.“',originalText:'Der Abend begann.\n\n„Hallo zusammen.“',settings,saveText:async()=>1}});
 await wrapper.findAll('button').find(button=>button.text()==='Alte Version *')!.trigger('click');await flushPromises();
 expect(wrapper.findAll('.script-speaker-input').map(input=>(input.element as HTMLInputElement).value)).toEqual(['Erzähler','?']);expect(mock.invoke).toHaveBeenCalledWith('save_project_character',expect.objectContaining({documentId:'doc',character:expect.objectContaining({name:'Erzähler',voiceId:''})}));
 expect(mock.invoke).toHaveBeenCalledWith('save_figure_script',expect.objectContaining({documentId:'doc',expectedRevision:0}));
 expect(mock.invoke).not.toHaveBeenCalledWith('get_block_workspace',expect.anything());
 await wrapper.findAll('button')[1]!.trigger('click');await flushPromises();
 expect(mock.invoke).toHaveBeenCalledWith('assign_script_speakers',expect.objectContaining({figures:['Erzähler']}));expect(wrapper.findAll('.script-speaker-input').map(input=>(input.element as HTMLInputElement).value)).toContain('Anna');expect(characters.map(c=>c.name)).toEqual(['Erzähler','Anna']);
 vi.spyOn(window,'confirm').mockReturnValue(true);await wrapper.findAll('button').find(button=>button.text()==='Für Blatt 04 aktivieren')!.trigger('click');await flushPromises();
 expect(mock.invoke).toHaveBeenCalledWith('apply_figure_script_to_blocks',{documentId:'doc',expectedRevision:0});expect(wrapper.text()).toContain('2 Blöcke');
});

it('keeps the LLM task sheet available when the local pass marked every block as certain',async()=>{
 let characters:any[]=[];
 mock.invoke.mockImplementation(async(cmd:string,args:any)=>{
  if(cmd==='get_figure_script')return {sourceRevision:0,currentRevision:0,stale:false,selectedView:'script',blocks:[]};
  if(cmd==='save_figure_script')return {sourceRevision:0,currentRevision:0,stale:false,selectedView:'script',blocks:args.blocks};
  if(cmd==='get_project_characters')return [...characters];
  if(cmd==='save_project_character'){characters.push({...args.character,id:`c${characters.length+1}`});return [...characters];}
  if(cmd==='assign_script_speakers')return args.blocks.map((block:any)=>({id:block.id,speaker:null}));
 });
 const settings={providerName:'Test',baseUrl:'http://localhost:1234/v1',model:'local',fontSize:19,lineHeight:1.9,hasApiKey:false};
 const wrapper=mount(FigureScriptWorkspace,{props:{documentId:'doc',revision:0,text:'Der Abend begann. Daniel sagte leise Hallo.',originalText:'Der Abend begann. Daniel sagte leise Hallo.',settings,saveText:async()=>1}});
 await wrapper.findAll('button').find(button=>button.text()==='Alte Version *')!.trigger('click');await flushPromises();
 expect(wrapper.text()).toContain('0 offene Sprecher');
 const llm=wrapper.findAll('button').find(button=>button.text().includes('LLM'))!;
 expect(llm.attributes('disabled')).toBeUndefined();
 await llm.trigger('click');await flushPromises();
 expect(mock.invoke).toHaveBeenCalledWith('assign_script_speakers',expect.objectContaining({blocks:[expect.objectContaining({currentSpeaker:'Erzähler',confidence:'certain'})]}));
});

it('edits and deletes exact text blocks and promotes a manual speaker to the figure workspace',async()=>{
 let revision=0,characters:any[]=[];
 const saveText=vi.fn(async()=>++revision);
 mock.invoke.mockImplementation(async(cmd:string,args:any)=>{
  if(cmd==='get_figure_script')return {sourceRevision:0,currentRevision:0,stale:false,selectedView:'script',blocks:[{id:'script-0',speaker:'?',text:'Alter Text.',confidence:'open'}]};
  if(cmd==='get_project_characters')return [...characters];
  if(cmd==='save_project_character'){characters.push({...args.character,id:'c1'});return [...characters];}
  if(cmd==='save_figure_script')return {sourceRevision:args.expectedRevision,currentRevision:args.expectedRevision,stale:false,selectedView:'script',blocks:args.blocks};
 });
 const settings={providerName:'Test',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false};
 const wrapper=mount(FigureScriptWorkspace,{props:{documentId:'doc',revision:0,text:'[?]\nAlter Text.',originalText:'[?]\nAlter Text.',settings,saveText}});await flushPromises();
 await wrapper.get('.script-speaker-input').setValue('Neue Figur');await flushPromises();
 expect(mock.invoke).toHaveBeenCalledWith('save_project_character',expect.objectContaining({documentId:'doc',character:expect.objectContaining({name:'Neue Figur'})}));
 await wrapper.get('.script-edit-block').trigger('click');await wrapper.get('.script-block-editor').setValue('Neuer Text.');await wrapper.get('.script-block-actions .primary').trigger('click');await flushPromises();
 expect(saveText).toHaveBeenCalledWith('[?]\nNeuer Text.');expect(mock.invoke).toHaveBeenCalledWith('save_figure_script',expect.objectContaining({expectedRevision:1,blocks:[expect.objectContaining({text:'Neuer Text.',speaker:'Neue Figur'})]}));
 await wrapper.setProps({text:'[?]\nNeuer Text.',revision:1});vi.spyOn(window,'confirm').mockReturnValue(true);await wrapper.get('.script-edit-block').trigger('click');await wrapper.get('.script-block-actions .danger').trigger('click');await flushPromises();
 expect(saveText).toHaveBeenLastCalledWith('');expect(mock.invoke).toHaveBeenCalledWith('save_figure_script',expect.objectContaining({expectedRevision:2,blocks:[]}));
});

it('focuses the script block that overlaps a block opened from sheet 04',async()=>{
 mock.invoke.mockImplementation(async(cmd:string)=>cmd==='get_figure_script'?{sourceRevision:0,currentRevision:0,stale:false,selectedView:'script',blocks:[{id:'script-0',speaker:'Erzähler',text:'Erster Text.',confidence:'certain'},{id:'script-1',speaker:'Anna',text:'Zweiter Text.',confidence:'certain'}]}:cmd==='get_project_characters'?[]:undefined);
 const settings={providerName:'Test',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false};
 const wrapper=mount(FigureScriptWorkspace,{props:{documentId:'doc',revision:0,text:'[Erzähler]\nErster Text.\n\n[Anna]\nZweiter Text.',originalText:'',settings,saveText:async()=>1,focusRange:{startByte:34,endByte:47}}});await flushPromises();
 expect(wrapper.findAll('.figure-script-block')[1]!.classes()).toContain('focused');
});

it('uses the Python speaker engine for a Hörspiel and marks muted speech tags',async()=>{
 let characters:any[]=[];
 mock.invoke.mockImplementation(async(cmd:string,args:any)=>{
  if(cmd==='get_figure_script')return undefined;
  if(cmd==='save_figure_script')return {stale:false,blocks:args.blocks};
  if(cmd==='get_project_characters')return [...characters];
  if(cmd==='save_project_character'){characters.push({...args.character,id:`c${characters.length+1}`});return [...characters];}
  if(cmd==='convert_hoerspiel_script')return {blocks:[{id:'script-0',speaker:'Anna',text:'„Hallo“',confidence:'certain'},{id:'script-1',speaker:'Erzähler',text:'sagte Anna.',confidence:'certain',skip:true}],figures:['Erzähler','Anna'],genders:{Anna:'weiblich'}};
 });
 const settings={providerName:'',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false};
 const wrapper=mount(FigureScriptWorkspace,{props:{documentId:'hoerspiel',revision:0,text:'„Hallo“, sagte Anna.',originalText:'',settings,saveText:async()=>1}});
 await flushPromises();
 await wrapper.findAll('button')[0]!.trigger('click');await flushPromises();
 expect(mock.invoke).toHaveBeenCalledWith('convert_hoerspiel_script',{text:'„Hallo“, sagte Anna.',figures:[]});
 expect(wrapper.text()).toContain('wird nicht gesprochen');expect(wrapper.text()).toContain('Anna (w)');
});
