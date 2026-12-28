import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { mount, flushPromises, type VueWrapper } from '@vue/test-utils';
import AnnotatedEditor from './AnnotatedEditor.vue';
const clipboard=vi.hoisted(()=>({read:vi.fn(),write:vi.fn()}));
vi.mock('@tauri-apps/api/core',()=>({isTauri:()=>true}));
vi.mock('@tauri-apps/plugin-clipboard-manager',()=>({readText:clipboard.read,writeText:clipboard.write}));
let wrapper:VueWrapper;
beforeAll(()=>{
  if(!Range.prototype.getClientRects) Range.prototype.getClientRects=function(){return document.body.getClientRects();};
  if(!Range.prototype.getBoundingClientRect) Range.prototype.getBoundingClientRect=function(){return document.body.getBoundingClientRect();};
});
afterEach(()=>wrapper?.unmount());
describe('Decorated plaintext editor',()=>{
  it('preserves Unicode, CRLF, blank lines and trailing newline through edits',async()=>{
    const text='Grüße 👋\r\n\r\nEnde\n';
    wrapper=mount(AnnotatedEditor,{props:{modelValue:text,documentId:'d1',disabled:false,marks:[]}});
    (wrapper.vm as unknown as {replaceText:(t:string)=>void}).replaceText(text+'!');
    expect(wrapper.emitted('input')!.slice(-1)[0]).toEqual([text+'!']);
  });
  it('renders all three colors and opens overlapping possibilities on click or keyboard',async()=>{
    wrapper=mount(AnnotatedEditor,{props:{modelValue:'Fehler neue Version',documentId:'d1',disabled:false,marks:[{id:'s:1',from:0,to:6,color:'red'},{id:'c:1',from:7,to:11,color:'green'},{id:'c:2',from:12,to:19,color:'orange'}]}});
    await wrapper.get('.mark-red').trigger('click');expect(wrapper.emitted('mark')!.slice(-1)[0]).toEqual([['s:1']]);
    await wrapper.get('.mark-orange').trigger('keydown',{key:'Enter'});expect(wrapper.emitted('mark')!.slice(-1)[0]).toEqual([['c:2']]);
    expect(wrapper.get('.mark-green').attributes('role')).toBe('button');
  });
  it('uses a short German context menu and clears selection and undo on document switch',async()=>{
    wrapper=mount(AnnotatedEditor,{attachTo:document.body,props:{modelValue:'Text',documentId:'d1',disabled:false,marks:[]}});
    (wrapper.vm as unknown as {select:(a:number,b:number)=>void}).select(0,4);
    await wrapper.get('.cm-content').trigger('contextmenu',{clientX:10,clientY:10});
    const menu=document.querySelector('[role=menu]')!;
    expect(menu.textContent).toContain('Grammatik prüfen');expect(menu.querySelectorAll('button')).toHaveLength(5);
    const check=menu.querySelectorAll('button')[4]!;check.dispatchEvent(new MouseEvent('click',{bubbles:true}));
    expect(wrapper.emitted('check')!.slice(-1)[0]).toEqual([true]);
    await wrapper.setProps({modelValue:'Anderes Dokument',documentId:'d2'});
    expect(wrapper.emitted('selection')!.slice(-1)[0]).toEqual([{from:0,to:0}]);
    vi.restoreAllMocks();
  });
  it('reads the native clipboard only on Paste and replaces exactly the captured selection',async()=>{
    clipboard.read.mockResolvedValue('Grüße 👋');
    wrapper=mount(AnnotatedEditor,{attachTo:document.body,props:{modelValue:'Ein Text',documentId:'d1',disabled:false,marks:[]}});
    expect(clipboard.read).not.toHaveBeenCalled();
    (wrapper.vm as unknown as {select:(a:number,b:number)=>void}).select(4,8);
    await wrapper.get('.cm-content').trigger('contextmenu',{clientX:10,clientY:10});
    document.querySelector('[role=menu]')!.querySelectorAll('button')[1]!.dispatchEvent(new MouseEvent('click',{bubbles:true}));
    await flushPromises();expect(clipboard.read).toHaveBeenCalledOnce();expect(wrapper.emitted('input')!.slice(-1)[0]).toEqual(['Ein Grüße 👋']);
  });

});

it('keeps block text read-only while allowing selection and copying',async()=>{
 wrapper=mount(AnnotatedEditor,{attachTo:document.body,props:{modelValue:'Blocktext',documentId:'b1',disabled:false,readOnly:true,marks:[]}});
 (wrapper.vm as unknown as {select:(a:number,b:number)=>void}).select(0,5);
 expect(wrapper.emitted('selection')!.slice(-1)[0]).toEqual([{from:0,to:5}]);
 await wrapper.get('.cm-content').trigger('contextmenu',{clientX:10,clientY:10});
 expect(document.querySelector('[role=menu]')!.querySelectorAll('button')).toHaveLength(2);
 expect(document.querySelector('[role=menu]')!.textContent).not.toContain('Einfügen');
 expect(wrapper.emitted('input')).toBeUndefined();
});

it('splits the captured selection from the read-only block menu even after focus moves',async()=>{
 wrapper=mount(AnnotatedEditor,{attachTo:document.body,props:{modelValue:'Äpfel\n\n😀 Ende',documentId:'block',disabled:false,readOnly:true,canSplit:true,marks:[]}});
 const api=wrapper.vm as unknown as {select:(from:number,to:number)=>void};api.select(7,9);
 await wrapper.get('.cm-content').trigger('contextmenu',{clientX:10,clientY:10});api.select(0,0);
 const button=Array.from(document.querySelectorAll<HTMLButtonElement>('[role=menuitem]')).find(b=>b.textContent==='Auswahl in Blöcke')!;button.click();await flushPromises();
 expect(wrapper.emitted('splitSelection')).toEqual([[{from:7,to:9}]]);expect(wrapper.emitted('input')).toBeUndefined();
});
it('renders the captured passage from the read-only context menu',async()=>{
 wrapper=mount(AnnotatedEditor,{attachTo:document.body,props:{modelValue:'Äpfel und Birnen',documentId:'block',disabled:false,readOnly:true,canRenderSelection:true,marks:[]}});
 const api=wrapper.vm as unknown as {select:(from:number,to:number)=>void};api.select(0,5);
 await wrapper.get('.cm-content').trigger('contextmenu',{clientX:10,clientY:10});api.select(0,0);
 const button=Array.from(document.querySelectorAll<HTMLButtonElement>('[role=menuitem]')).find(b=>b.textContent==='Markierte Passage vertonen')!;
 button.click();await flushPromises();expect(wrapper.emitted('renderSelection')).toEqual([[{from:0,to:5}]]);
});
it('disables block splitting without a selection and dismisses an obsolete menu on document change',async()=>{
 wrapper=mount(AnnotatedEditor,{attachTo:document.body,props:{modelValue:'Text',documentId:'b1',disabled:false,readOnly:true,canSplit:true,marks:[]}});
 await wrapper.get('.cm-content').trigger('contextmenu',{clientX:10,clientY:10});const button=Array.from(document.querySelectorAll<HTMLButtonElement>('[role=menuitem]')).find(b=>b.textContent==='Auswahl in Blöcke')!;expect(button.disabled).toBe(true);button.click();expect(wrapper.emitted('splitSelection')).toBeUndefined();
 await wrapper.setProps({documentId:'b2',modelValue:'Anderer Text'});expect(document.querySelector('[role=menu]')).toBeNull();
});
