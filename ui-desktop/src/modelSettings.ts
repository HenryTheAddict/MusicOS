export function openModels(){
 window.dispatchEvent(new CustomEvent('musicos-settings-tab',{detail:'Models'}));
 document.getElementById('settings-tab-Models')?.focus();
}
