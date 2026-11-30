export function openModels(focus=true){
 sessionStorage.setItem('musicos-settings-tab','Models');
 window.dispatchEvent(new CustomEvent('musicos-settings-tab',{detail:'Models'}));
 if(focus)document.getElementById('settings-tab-Models')?.focus();
}
