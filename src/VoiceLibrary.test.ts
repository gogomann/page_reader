import {mount,flushPromises,type VueWrapper} from '@vue/test-utils';
import {afterEach,beforeEach,describe,it,expect,vi} from 'vitest';
import VoiceLibrary from './VoiceLibrary.vue';
import type {VoiceLibrary as Library} from './types';
const mocks=vi.hoisted(()=>({invoke:vi.fn()}));vi.mock('@tauri-apps/api/core',()=>({invoke:mocks.invoke}));
const fixture=():Library=>({sampleText:'Guten Abend. Hier beginnt die Geschichte.',voices:[{profileId:'one',voiceId:'coral',providerName:'Coral',name:'',age:'',gender:'',description:''},{profileId:'two',voiceId:'coral',providerName:'Anderer Anbieter',name:'Andere Stimme',age:'child',gender:'male',description:''}],samples:[],presets:[]});
let wrapper:VueWrapper;
beforeEach(()=>{vi.clearAllMocks();URL.createObjectURL=vi.fn(()=> 'blob:sample');URL.revokeObjectURL=vi.fn();mocks.invoke.mockImplementation(async()=>fixture());});afterEach(()=>wrapper?.unmount());
async function start(){wrapper=mount(VoiceLibrary,{props:{profileId:'one',defaultVoiceId:'coral',disabled:false}});await flushPromises();}
describe('Zentrale Hörproben und Stimmenbeschreibung',()=>{
 it('loads local voices without generating samples and keeps identical voice IDs separated by provider',async()=>{
  await start();expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith('get_voice_library');expect(wrapper.get('#library-sample-text').element).toHaveProperty('value',fixture().sampleText);expect(wrapper.get('#library-voice-choice').text()).not.toContain('Andere Stimme');expect(wrapper.get('#library-voice-age').element).toHaveProperty('value','');
 });
 it('renders only a user-edited standard text without a project and saves personal voice metadata',async()=>{
  let lib=fixture();mocks.invoke.mockImplementation(async(cmd:string,args:any)=>{if(cmd==='get_voice_library')return lib;if(cmd==='render_voice_sample'){lib={...lib,sampleText:args.text,samples:[{id:'sample1',profileId:args.profileId,voiceId:args.voiceId,createdAt:'1',durationMs:1000,input:{provider:'OpenAI',baseUrl:'https://api.openai.com/v1',model:'tts-1',voiceId:args.voiceId,text:args.text,direction:'',pace:1,pauseMs:0},originalFormat:'wav'}]};return lib;}if(cmd==='read_voice_sample')return new ArrayBuffer(44);if(cmd==='save_voice_info'){lib={...lib,voices:[args.voice]};return lib;}return lib;});
  await start();await wrapper.get('#library-sample-text').setValue('Mein kurzer Probetext');await wrapper.get('.library-render-sample').trigger('click');await flushPromises();expect(mocks.invoke).toHaveBeenCalledWith('render_voice_sample',{profileId:'one',voiceId:'coral',text:'Mein kurzer Probetext'});expect(wrapper.get('audio').attributes('src')).toBe('blob:sample');
  await wrapper.get('#library-voice-name').setValue('Erika');await wrapper.get('#library-voice-age').setValue('senior');await wrapper.get('#library-voice-gender').setValue('female');await wrapper.get('#library-voice-description').setValue('Warm und ruhig, geeignet für Erzählungen');
  expect(wrapper.get('#library-voice-choice').attributes('disabled')).toBeDefined();await wrapper.findAll('button').find(b=>b.text()==='Stimme & Probetext speichern')!.trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('save_voice_info',{voice:{profileId:'one',voiceId:'coral',providerName:'Coral',name:'Erika',age:'senior',gender:'female',description:'Warm und ruhig, geeignet für Erzählungen'}});expect(wrapper.get('#library-voice-choice').text()).toContain('Erika · Weiblich · Großeltern');wrapper.unmount();expect(URL.revokeObjectURL).toHaveBeenCalledWith('blob:sample');
 });
 it('keeps failed probe edits and produces no false player or saved sample',async()=>{
  await start();await wrapper.get('#library-sample-text').setValue('Behalten');mocks.invoke.mockRejectedValue('TTS nicht verfügbar');await wrapper.get('.library-render-sample').trigger('click');await flushPromises();expect(wrapper.find('audio').exists()).toBe(false);expect(wrapper.text()).toContain('TTS nicht verfügbar');expect(wrapper.get('#library-sample-text').element).toHaveProperty('value','Behalten');
 });
 it('does not render with an unsaved provider and persists a changed test text on flush',async()=>{
  await start();await wrapper.setProps({disabled:true});expect(wrapper.get('.library-render-sample').attributes('disabled')).toBeDefined();await wrapper.setProps({disabled:false});await wrapper.get('#library-sample-text').setValue('Neuer Text');await (wrapper.vm as unknown as {flush:()=>Promise<void>}).flush();expect(mocks.invoke).toHaveBeenCalledWith('save_voice_sample_text',{text:'Neuer Text'});
 });
});
