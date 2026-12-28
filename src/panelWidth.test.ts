import {mount} from '@vue/test-utils';
import {defineComponent,ref,nextTick} from 'vue';
import {it,expect} from 'vitest';
import {usePanelWidth} from './panelWidth';
it('retains the preferred width across narrow windows and reloads',async()=>{
 const key='test-panel-width';localStorage.setItem(key,'470');const original=window.innerWidth;
 const component=defineComponent({setup(){const host=ref<HTMLElement>();const panel=usePanelWidth(key,240,160,480,host,540);return {host,...panel};},template:'<div ref="host">{{ width }} / {{ maximum }}<button @click="width=450">Breite</button></div>'});
 const wrapper=mount(component);await nextTick();expect(wrapper.text()).toContain('470');Object.defineProperty(window,'innerWidth',{value:850,writable:true,configurable:true});window.dispatchEvent(new Event('resize'));await nextTick();expect(wrapper.text()).toContain('310 / 310');expect(localStorage.getItem(key)).toBe('470');window.innerWidth=1280;window.dispatchEvent(new Event('resize'));await nextTick();expect(wrapper.text()).toContain('470');await wrapper.get('button').trigger('click');expect(localStorage.getItem(key)).toBe('450');wrapper.unmount();const second=mount(component);expect(second.text()).toContain('450');second.unmount();window.innerWidth=original;localStorage.removeItem(key);
});
