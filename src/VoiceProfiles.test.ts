import {mount,flushPromises} from '@vue/test-utils';
import {it,expect,vi} from 'vitest';
import VoiceProfiles from './VoiceProfiles.vue';
const mock=vi.hoisted(()=>({invoke:vi.fn()}));vi.mock('@tauri-apps/api/core',()=>({invoke:mock.invoke}));
HTMLMediaElement.prototype.play=vi.fn(async()=>{});
const settings={providerName:'Test',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false,ttsProfiles:[{id:'one',name:'Studio',adapter:'openai' as const,baseUrl:'https://api.openai.com/v1',model:'gpt-4o-mini-tts',voiceId:'coral',format:'wav'}]};
it('keeps two prepared variants of one provider voice and includes the name in the first sample sentence',async()=>{
 const library={sampleText:'',voices:[],samples:[],presets:[] as any[]};
 mock.invoke.mockImplementation(async(cmd:string,args:any)=>{
  if(cmd==='import_legacy_voice_presets')return library;
  if(cmd==='list_tts_voices')return [{id:'coral',name:'Coral'}];
  if(cmd==='save_voice_preset'){const preset={...args.preset,id:args.preset.id||String(library.presets.length+1)};library.presets.push(preset);return {...library,presets:[...library.presets]};}
  if(cmd==='render_voice_preset_sample')return {...library,samples:[{id:'sample',presetId:args.presetId,profileId:'one',voiceId:'coral',createdAt:'1',durationMs:1000,input:{text:args.text},originalFormat:'wav'}]};
  if(cmd==='read_voice_sample')return new ArrayBuffer(44);
 });
 const wrapper=mount(VoiceProfiles,{props:{settings}});await flushPromises();expect(wrapper.find('#voice-name').exists()).toBe(false);await wrapper.findAll('button').find(b=>b.text()==='＋ Neue Voice')!.trigger('click');await flushPromises();await wrapper.get('#voice-source').setValue('coral');await wrapper.get('#voice-name').setValue('Diana jung');await wrapper.get('#voice-age').setValue('22 Jahre');await wrapper.get('#voice-instruction').setValue('Jung sprechen');await wrapper.get('#voice-sample').setValue('Guten Abend.');await wrapper.findAll('button').find(b=>b.text()==='Beispiel erstellen')!.trigger('click');await flushPromises();
 expect(mock.invoke).toHaveBeenCalledWith('render_voice_preset_sample',{presetId:'1',text:'Diana jung sagt: Guten Abend.'});
 await wrapper.findAll('button').find(b=>b.text()==='← Alle Voices')!.trigger('click');await wrapper.findAll('button').find(b=>b.text()==='＋ Neue Voice')!.trigger('click');await wrapper.get('#voice-source').setValue('coral');await wrapper.get('#voice-name').setValue('Diana Oma');await wrapper.get('#voice-age').setValue('90 Jahre');await (wrapper.vm as unknown as {flush:()=>Promise<void>}).flush();await flushPromises();
 expect(library.presets).toHaveLength(2);expect(library.presets[0].voiceId).toBe(library.presets[1].voiceId);expect(wrapper.text()).toContain('Diana Oma');wrapper.unmount();
});
it('opens a saved voice by clicking its table row and shows its data in the form below',async()=>{
 const library={sampleText:'',voices:[],samples:[],presets:[{id:'saved',profileId:'one',voiceId:'coral',name:'Diana Oma',age:'90 Jahre',gender:'female',instruction:'Alt und ruhig sprechen'}]};
 mock.invoke.mockImplementation(async(cmd:string)=>cmd==='import_legacy_voice_presets'?library:cmd==='list_tts_voices'?[{id:'coral',name:'Coral'}]:null);
 const wrapper=mount(VoiceProfiles,{props:{settings}});await flushPromises();expect(wrapper.find('#voice-name').exists()).toBe(false);
 const row=wrapper.get('.voice-row');expect(row.attributes('tabindex')).toBe('0');await row.trigger('click');await flushPromises();
 expect(wrapper.find('.voice-table').exists()).toBe(false);expect(wrapper.get('.voice-detail-page h3').text()).toBe('Diana Oma');expect((wrapper.get('#voice-name').element as HTMLInputElement).value).toBe('Diana Oma');expect((wrapper.get('#voice-instruction').element as HTMLTextAreaElement).value).toBe('Alt und ruhig sprechen');
 expect((wrapper.get('#voice-age').element as HTMLInputElement).value).toBe('90 Jahre');wrapper.unmount();
});
it('paginates after ten voices and plays or deletes a list sample with one click',async()=>{
 const presets=Array.from({length:11},(_,index)=>({id:`v${index+1}`,profileId:'one',voiceId:'coral',name:`Voice ${String(index+1).padStart(2,'0')}`,age:'adult',gender:'',instruction:''}));
 let library:any={sampleText:'',voices:[],presets,samples:[{id:'sample',presetId:'v1',profileId:'one',voiceId:'coral',createdAt:'1',durationMs:1000,input:{text:'Hallo'},originalFormat:'wav'}]};
 vi.spyOn(window,'confirm').mockReturnValue(true);
 mock.invoke.mockImplementation(async(cmd:string)=>{if(cmd==='import_legacy_voice_presets')return library;if(cmd==='read_voice_sample')return new ArrayBuffer(44);if(cmd==='delete_voice_sample'){library={...library,samples:[]};return library;}return [];});
 const wrapper=mount(VoiceProfiles,{props:{settings}});await flushPromises();
 expect(wrapper.findAll('.voice-row')).toHaveLength(10);expect(wrapper.text()).toContain('Seite 1 von 2');expect(wrapper.text()).not.toContain('Voice 11');
 await wrapper.findAll('.voice-row')[0]!.findAll('button')[0]!.trigger('click');await flushPromises();expect(HTMLMediaElement.prototype.play).toHaveBeenCalled();
 await wrapper.findAll('.voice-row')[0]!.findAll('button')[1]!.trigger('click');await flushPromises();expect(mock.invoke).toHaveBeenCalledWith('delete_voice_sample',{sampleId:'sample'});
 await wrapper.findAll('.voice-pagination button')[1]!.trigger('click');expect(wrapper.text()).toContain('Voice 11');wrapper.unmount();
});
it('shows providers in their own column and filters before pagination',async()=>{
 const presets=Array.from({length:11},(_,index)=>({id:`v${index+1}`,profileId:'one',voiceId:index===10?'special':'coral',name:`Voice ${index+1}`,age:'adult',gender:'',instruction:''}));
 mock.invoke.mockImplementation(async(cmd:string)=>cmd==='import_legacy_voice_presets'?{sampleText:'',voices:[],samples:[],presets}:[]);
 const wrapper=mount(VoiceProfiles,{props:{settings}});await flushPromises();
 expect(wrapper.findAll('th').map(cell=>cell.text())).toContain('Provider');expect(wrapper.get('.voice-row').text()).toContain('Studio');
 await wrapper.get('#voice-filter').setValue('special');expect(wrapper.findAll('.voice-row')).toHaveLength(1);expect(wrapper.text()).not.toContain('Seite 1 von 2');
 wrapper.unmount();
});
