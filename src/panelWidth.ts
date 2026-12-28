import {computed,onMounted,onUnmounted,ref,watch,type Ref} from 'vue';
export function usePanelWidth(key:string,fallback:number,min:number,max:number,host:Ref<HTMLElement|null|undefined>,reserve:number) {
 const clamp=(n:number)=>Math.round(Math.min(max,Math.max(min,n)));
 let initial=fallback;try {const saved=localStorage.getItem(key);if(saved!==null && Number.isFinite(Number(saved)))initial=clamp(Number(saved));} catch { /* The layout still works with storage disabled. */ }
 const preferred=ref(initial),available=ref(window.innerWidth);
 const maximum=computed(()=>Math.max(min,Math.min(max,available.value-reserve)));
 const width=computed({get:()=>Math.min(preferred.value,maximum.value),set:(value:number)=>{preferred.value=clamp(value);}});
 watch(preferred,value=>{try {localStorage.setItem(key,String(value));} catch { /* Keep the current session's layout. */ }});
 let observer:ResizeObserver|undefined;
 function measure() {available.value=host.value?.clientWidth || window.innerWidth;}
 function observe() {observer?.disconnect();measure();if(host.value && typeof ResizeObserver!=='undefined') {observer=new ResizeObserver(measure);observer.observe(host.value);}}
 watch(host,observe,{flush:'post'});onMounted(()=>{observe();window.addEventListener('resize',measure);});onUnmounted(()=>{observer?.disconnect();window.removeEventListener('resize',measure);});
 return {width,maximum};
}
