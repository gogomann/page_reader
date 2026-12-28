import {mount,flushPromises} from '@vue/test-utils';
import {afterEach,it,expect,vi} from 'vitest';
import TimelineWorkspace from './TimelineWorkspace.vue';
import type {TimelineClip} from './types';

const mocks=vi.hoisted(()=>({invoke:vi.fn(),open:vi.fn(),save:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({invoke:mocks.invoke}));
vi.mock('@tauri-apps/plugin-dialog',()=>({open:mocks.open,save:mocks.save}));

const block={id:'b1',startByte:0,endByte:5,text:'Hallo',characterId:null,direction:'',note:'Regen vor dem Satz',pace:1,pauseMs:0,reviewRequired:false};
const speech:TimelineClip={id:'speech',kind:'speech',sourceId:'b1',blockId:'b1',startMs:0,durationMs:1000,gainPercent:100,label:'Block 0001',text:'Hallo',note:'Regen vor dem Satz',takeId:'take'};
const sound:TimelineClip={id:'sound',kind:'sound',sourceId:'snippet',blockId:null,startMs:1500,durationMs:500,gainPercent:100,label:'Regen.wav',text:'',note:'',takeId:null};
function setup(items:TimelineClip[]=[speech,sound],preservePlayhead=false,stale=false){
 if(!preservePlayhead)localStorage.removeItem('audiobook-studio:playhead:doc');
 mocks.invoke.mockReset();mocks.open.mockReset();mocks.save.mockReset();
 mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='get_block_workspace'?{blocks:[block],characters:[],stale}:cmd==='get_timeline_clips'?items:cmd==='export_timeline'?'/tmp/Buch.wav':cmd==='read_audio'||cmd==='read_sound_snippet'?new Uint8Array([1,2]):items);
 return mount(TimelineWorkspace,{props:{documentId:'doc',title:'Buch',bookName:'Mein Buch'}});
}
afterEach(()=>{vi.unstubAllGlobals();});

it('lays speech and sound clips on a time ruler, shows the author note, and exports the cut',async()=>{
 const wrapper=setup();await flushPromises();
 expect(wrapper.get('.timeline-speech-item').attributes('style')).toContain('width: 52px');
 expect(wrapper.get('.timeline-speech-item').text()).toContain('Mein Buch_Block0001_Stimme');
 expect(wrapper.get('.timeline-sound-item').attributes('style')).toContain('left: 78px');
 await wrapper.get('.timeline-speech-item').trigger('click');
 expect(wrapper.text()).toContain('Regen vor dem Satz');
 mocks.save.mockResolvedValue('/tmp/Buch.wav');
 await wrapper.get('.timeline-heading button.primary').trigger('click');await flushPromises();
 expect(mocks.invoke).toHaveBeenCalledWith('export_timeline',{documentId:'doc',path:'/tmp/Buch.wav'});
 wrapper.unmount();
});

it.each([false,true])('allows exporting available audio when blocks have no recording (stale: %s)',async(stale)=>{
 const wrapper=setup([sound],false,stale);
 await flushPromises();
 mocks.save.mockResolvedValue('/tmp/Buch.wav');
 expect(wrapper.get('.timeline-heading button.primary').attributes('disabled')).toBeUndefined();
 await wrapper.get('.timeline-heading button.primary').trigger('click');await flushPromises();
 expect(mocks.invoke).toHaveBeenCalledWith('export_timeline',{documentId:'doc',path:'/tmp/Buch.wav'});
 wrapper.unmount();
});

it('exports only active voices to a chosen folder and selected format',async()=>{
 const wrapper=setup([speech,{...speech,id:'missing',sourceId:'b2',blockId:'b2',label:'Block 0002',takeId:null},sound]);await flushPromises();
 mocks.open.mockResolvedValue('/tmp/voices');
 mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='export_active_voices'?['/tmp/voices/Mein Buch_Block0001_Stimme.mp3']:[speech,sound]);
 await wrapper.get('.timeline-export-actions select').setValue('mp3');
 await wrapper.get('.timeline-export-actions button:first-of-type').trigger('click');await flushPromises();
 expect(mocks.open).toHaveBeenCalledWith({title:'Ordner für aktive Stimmen wählen',directory:true,multiple:false});
 expect(mocks.invoke).toHaveBeenCalledWith('export_active_voices',{documentId:'doc',folder:'/tmp/voices',format:'mp3'});
 expect(wrapper.text()).toContain('1 Stimme als MP3 exportiert');
 wrapper.unmount();
});

it('moves a clip to create a silent gap, copies a selected sound and uploads another',async()=>{
 const wrapper=setup();await flushPromises();
 const target=wrapper.get('.timeline-sound-item');
 target.element.dispatchEvent(new MouseEvent('pointerdown',{button:0,clientX:100,bubbles:true}));
 window.dispatchEvent(new MouseEvent('pointermove',{clientX:152}));
 window.dispatchEvent(new MouseEvent('pointerup'));
 await flushPromises();
 expect(mocks.invoke).toHaveBeenCalledWith('move_timeline_clip',{documentId:'doc',clipId:'sound',startMs:2500});
 await wrapper.get('.timeline-sound-item').trigger('click');
 await wrapper.get('.timeline-inspector-actions button').trigger('click');await flushPromises();
 expect(mocks.invoke).toHaveBeenCalledWith('copy_timeline_clip',{documentId:'doc',clipId:'sound'});
 mocks.open.mockResolvedValue('/tmp/Glas.wav');
 mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='plan_sound_conversion'?{sourcePath:'/tmp/Glas.wav',outputPath:'/tmp/Glas_studio.wav',sourceFormat:'wav'}:cmd==='convert_sound_file'?'/tmp/Glas_studio.wav':[speech,sound]);
 vi.stubGlobal('confirm',vi.fn(()=>true));
 await wrapper.get('.timeline-controls button:nth-of-type(2)').trigger('click');await flushPromises();
 expect(mocks.invoke).toHaveBeenCalledWith('convert_sound_file',{path:'/tmp/Glas.wav',outputPath:'/tmp/Glas_studio.wav'});
 expect(mocks.invoke).toHaveBeenCalledWith('upload_timeline_sound',{documentId:'doc',path:'/tmp/Glas_studio.wav',atMs:0});
 wrapper.unmount();
});

it('packs all clips from 00:00 without gaps',async()=>{
 const packed=[{...speech,startMs:0},{...sound,startMs:1000}];
 const wrapper=setup();await flushPromises();
 mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='pack_timeline_clips'?packed:[speech,sound]);
 const button=wrapper.findAll('.timeline-controls button').find(item=>item.text()==='Auf Anfang')!;
 await wrapper.get('[aria-label="Standardpause zwischen Clips in Sekunden"]').setValue('1.5');
 await button.trigger('click');await flushPromises();
 expect(mocks.invoke).toHaveBeenCalledWith('pack_timeline_clips',{documentId:'doc',gapMs:1500});
 expect(wrapper.get('.timeline-sound-item').attributes('style')).toContain('left: 52px');
 wrapper.unmount();
});

it('selects multiple clips and moves them together with the cursor',async()=>{
 const secondSound:TimelineClip={...sound,id:'sound-2',sourceId:'snippet-2',startMs:2500,label:'Wind.wav'};
 const items=[speech,sound,secondSound];
 const wrapper=setup(items);await flushPromises();
 const [first,second]=wrapper.findAll('.timeline-sound-item');
 first!.element.dispatchEvent(new MouseEvent('pointerdown',{button:0,clientX:100,bubbles:true}));
 window.dispatchEvent(new MouseEvent('pointerup'));
 second!.element.dispatchEvent(new MouseEvent('pointerdown',{button:0,clientX:120,ctrlKey:true,bubbles:true}));
 window.dispatchEvent(new MouseEvent('pointerup'));
 await wrapper.vm.$nextTick();
 expect(wrapper.findAll('.timeline-item.selected')).toHaveLength(2);
 first!.element.dispatchEvent(new MouseEvent('pointerdown',{button:0,clientX:100,bubbles:true}));
 window.dispatchEvent(new MouseEvent('pointermove',{clientX:152}));
 window.dispatchEvent(new MouseEvent('pointerup'));
 await flushPromises();
 expect(mocks.invoke).toHaveBeenCalledWith('move_timeline_clips',{documentId:'doc',clipIds:['sound','sound-2'],deltaMs:1000});
 wrapper.unmount();
});

it('asks before conversion and leaves the timeline unchanged when canceled',async()=>{
 const wrapper=setup();await flushPromises();
 mocks.open.mockResolvedValue('/tmp/Atmo.flac');
 mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='plan_sound_conversion'?{sourcePath:'/tmp/Atmo.flac',outputPath:'/tmp/Atmo_studio.wav',sourceFormat:'flac'}:[speech,sound]);
 const confirm=vi.fn(()=>false);vi.stubGlobal('confirm',confirm);
 await wrapper.get('.timeline-controls button:nth-of-type(2)').trigger('click');await flushPromises();
 expect(confirm).toHaveBeenCalledWith(expect.stringContaining('/tmp/Atmo_studio.wav'));
 expect(mocks.invoke.mock.calls.some(([cmd])=>cmd==='convert_sound_file'||cmd==='upload_timeline_sound')).toBe(false);
 wrapper.unmount();
});

it('reorders speech on the timeline without moving the other clips',async()=>{
 const second:TimelineClip={...speech,id:'speech-2',sourceId:'b2',blockId:'b2',startMs:1000,label:'Block 0002',text:'Welt'};
 const items=[speech,second,sound];
 const wrapper=setup(items);await flushPromises();
 mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='move_timeline_clip'?[second,sound,{...speech,startMs:2000}]:items);
 const target=wrapper.get('.timeline-speech-item');
 target.element.dispatchEvent(new MouseEvent('pointerdown',{button:0,clientX:100,bubbles:true}));
 window.dispatchEvent(new MouseEvent('pointermove',{clientX:204}));
 window.dispatchEvent(new MouseEvent('pointerup'));
 await flushPromises();
 expect(mocks.invoke).toHaveBeenCalledWith('move_timeline_clip',{documentId:'doc',clipId:'speech',startMs:2000});
 expect(wrapper.findAll('.timeline-speech-item')[0].attributes('aria-label')).toContain('Block0002');
 expect(wrapper.findAll('.timeline-speech-item')[1].attributes('style')).toContain('left: 104px');
 expect(wrapper.get('.timeline-sound-item').attributes('style')).toContain('left: 78px');
 wrapper.unmount();
});

it('shows no loading text while audio loads and reports playback errors',async()=>{
 class FakeAudioContext {currentTime=0;destination={};decodeAudioData(){return Promise.resolve({duration:10});}createBufferSource(){return {buffer:null,connect:vi.fn(),start:vi.fn(),stop:vi.fn()};}createGain(){return {gain:{value:1},connect:vi.fn()};}resume(){return Promise.resolve();}close(){return Promise.resolve();}}
 vi.stubGlobal('AudioContext',FakeAudioContext);
 const wrapper=setup();await flushPromises();
 let rejectRead:(reason:Error)=>void=()=>{};
 const pending=new Promise<Uint8Array>((_resolve,reject)=>{rejectRead=reject;});
 mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='read_audio'?pending:new Uint8Array([1,2]));
 await wrapper.get('.timeline-play').trigger('click');
 expect(wrapper.get('.timeline-play').text()).toContain('Stop');
 expect(wrapper.find('.timeline-message').exists()).toBe(false);
 expect(wrapper.text()).not.toContain('Audio wird geladen');
 rejectRead(new Error('Audiodatei fehlt'));
 await flushPromises();
 expect(wrapper.emitted('error')?.[0]?.[0]).toEqual(new Error('Audiodatei fehlt'));
 wrapper.unmount();
});

it('sets one sound clips volume during playback and saves it without changing speech',async()=>{
 const nodes:{gain:{value:number};connect:ReturnType<typeof vi.fn>}[]=[];
 class FakeAudioContext {currentTime=0;destination={};decodeAudioData(){return Promise.resolve({duration:10});}createBufferSource(){return {buffer:null,connect:vi.fn(),start:vi.fn(),stop:vi.fn()};}createGain(){const node={gain:{value:1},connect:vi.fn()};nodes.push(node);return node;}resume(){return Promise.resolve();}close(){return Promise.resolve();}}
 vi.stubGlobal('AudioContext',FakeAudioContext);
 const original={...sound,gainPercent:40};
 const wrapper=setup([speech,original]);await flushPromises();
 await wrapper.get('.timeline-sound-item').trigger('click');
 expect(wrapper.get('.timeline-gain').text()).toContain('40 %');
 await wrapper.get('.timeline-play').trigger('click');await flushPromises();
 expect(nodes).toHaveLength(1);
 expect(nodes[0]!.gain.value).toBeCloseTo(0.4);
 mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='set_timeline_sound_gain'?[speech,{...original,gainPercent:25}]:new Uint8Array([1,2]));
 await wrapper.get('.timeline-gain input').setValue('25');await flushPromises();
 expect(nodes[0]!.gain.value).toBeCloseTo(0.25);
 expect(mocks.invoke).toHaveBeenCalledWith('set_timeline_sound_gain',{documentId:'doc',clipId:'sound',gainPercent:25});
 expect(wrapper.get('.timeline-gain').text()).toContain('25 %');
 await wrapper.get('.timeline-play').trigger('click');
 wrapper.unmount();
});

it('plays every clip on one timeline and stops all sources',async()=>{
 const start=vi.fn(),stop=vi.fn(),close=vi.fn().mockResolvedValue(undefined),decode=vi.fn().mockResolvedValue({duration:10});
 class FakeAudioContext {currentTime=0;destination={};decodeAudioData=decode;createBufferSource(){return {buffer:null,connect:vi.fn(),start,stop};}createGain(){return {gain:{value:1},connect:vi.fn()};}resume(){return Promise.resolve();}close=close;}
 vi.stubGlobal('AudioContext',FakeAudioContext);
 const wrapper=setup();await flushPromises();
 await wrapper.get('.timeline-play').trigger('click');await flushPromises();
 expect(start).toHaveBeenCalledTimes(2);
 expect(start.mock.calls[1][0]-start.mock.calls[0][0]).toBeCloseTo(1.5);
 await wrapper.get('.timeline-play').trigger('click');
 expect(stop).toHaveBeenCalledTimes(2);expect(close).toHaveBeenCalled();
 expect(wrapper.get('.timeline-playhead').attributes('aria-valuenow')).toBe('0');
 wrapper.unmount();
});

it('seeks by ruler click or playhead drag, resumes inside a clip, and keeps the position after Stop',async()=>{
 const start=vi.fn(),stop=vi.fn(),decode=vi.fn().mockResolvedValue({duration:10});
 class FakeAudioContext {currentTime=0;destination={};decodeAudioData=decode;createBufferSource(){return {buffer:null,connect:vi.fn(),start,stop};}createGain(){return {gain:{value:1},connect:vi.fn()};}resume(){return Promise.resolve();}close(){return Promise.resolve();}}
 vi.stubGlobal('AudioContext',FakeAudioContext);
 const wrapper=setup();await flushPromises();
 const ruler=wrapper.get('.timeline-ruler');
 ruler.element.dispatchEvent(new MouseEvent('pointerdown',{button:0,clientX:26,bubbles:true}));
 window.dispatchEvent(new MouseEvent('pointerup',{clientX:26}));
 await flushPromises();
 expect(wrapper.get('.timeline-playhead').attributes('aria-valuenow')).toBe('500');
 await wrapper.get('.timeline-play').trigger('click');await flushPromises();
 expect(start).toHaveBeenCalledTimes(2);
 expect(start.mock.calls[0][1]).toBeCloseTo(0.5);
 expect(start.mock.calls[1][0]-start.mock.calls[0][0]).toBeCloseTo(1);
 await wrapper.get('.timeline-play').trigger('click');
 expect(wrapper.get('.timeline-playhead').attributes('aria-valuenow')).toBe('500');
 const handle=wrapper.get('.timeline-playhead');
 handle.element.dispatchEvent(new MouseEvent('pointerdown',{button:0,clientX:26,bubbles:true}));
 window.dispatchEvent(new MouseEvent('pointermove',{clientX:52}));
 window.dispatchEvent(new MouseEvent('pointerup',{clientX:52}));
 await flushPromises();
 expect(wrapper.get('.timeline-playhead').attributes('aria-valuenow')).toBe('1000');
 await wrapper.get('.timeline-play').trigger('click');await flushPromises();
 expect(start).toHaveBeenCalledTimes(3);
 expect(start.mock.calls[2][0]).toBeCloseTo(0.62);
 handle.element.dispatchEvent(new MouseEvent('pointerdown',{button:0,clientX:52,bubbles:true}));
 window.dispatchEvent(new MouseEvent('pointermove',{clientX:83}));
 window.dispatchEvent(new MouseEvent('pointerup',{clientX:83}));
 await flushPromises();
 expect(start).toHaveBeenCalledTimes(4);
 expect(start.mock.calls[3][1]).toBeCloseTo(0.1,1);
 expect(wrapper.get('.timeline-playhead').attributes('aria-valuenow')).toBe('1600');
 await wrapper.get('.timeline-play').trigger('click');
 expect(wrapper.get('.timeline-playhead').attributes('aria-valuenow')).toBe('1600');
 wrapper.unmount();
 const reopened=setup([speech,sound],true);await flushPromises();
 expect(reopened.get('.timeline-playhead').attributes('aria-valuenow')).toBe('1600');
 reopened.get('.timeline-playhead').element.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowLeft',bubbles:true}));
 await flushPromises();
 expect(reopened.get('.timeline-playhead').attributes('aria-valuenow')).toBe('1500');
 reopened.unmount();
});

it('toggles Play, Stop, Play with Space from the retained position without stealing input keys',async()=>{
 const start=vi.fn(),stop=vi.fn();
 class FakeAudioContext {currentTime=0;destination={};decodeAudioData(){return Promise.resolve({duration:10});}createBufferSource(){return {buffer:null,connect:vi.fn(),start,stop};}createGain(){return {gain:{value:1},connect:vi.fn()};}resume(){return Promise.resolve();}close(){return Promise.resolve();}}
 vi.stubGlobal('AudioContext',FakeAudioContext);
 const wrapper=setup();await flushPromises();
 wrapper.get('.timeline-ruler').element.dispatchEvent(new MouseEvent('pointerdown',{button:0,clientX:26,bubbles:true}));
 window.dispatchEvent(new MouseEvent('pointerup',{clientX:26}));await flushPromises();
 const space=(target:EventTarget,repeat=false)=>target.dispatchEvent(new KeyboardEvent('keydown',{key:' ',code:'Space',bubbles:true,repeat}));
 space(window);await flushPromises();
 expect(start).toHaveBeenCalledTimes(2);
 expect(start.mock.calls[0][1]).toBeCloseTo(0.5);
 space(window,true);await flushPromises();
 expect(stop).not.toHaveBeenCalled();
 space(window);await flushPromises();
 expect(stop).toHaveBeenCalledTimes(2);
 expect(wrapper.get('.timeline-playhead').attributes('aria-valuenow')).toBe('500');
 space(wrapper.get('.timeline-zoom input').element);await flushPromises();
 expect(start).toHaveBeenCalledTimes(2);
 const outside=document.createElement('div');document.body.append(outside);
 space(outside);await flushPromises();
 expect(start).toHaveBeenCalledTimes(2);
 outside.remove();
 space(window);await flushPromises();
 expect(start).toHaveBeenCalledTimes(4);
 expect(start.mock.calls[2][1]).toBeCloseTo(0.5);
 wrapper.unmount();
 space(window);await flushPromises();
 expect(start).toHaveBeenCalledTimes(4);
});
