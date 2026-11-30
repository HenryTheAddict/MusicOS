export function openModels(){
 sessionStorage.setItem('musicos-settings-tab','Models');
 window.dispatchEvent(new CustomEvent('musicos-settings-tab',{detail:'Models'}));
 document.getElementById('settings-tab-Models')?.focus();
}
