// An unsaved suggestion can be dismissed immediately. Only a saved assembly
// owns holes in the model, so only that case needs a removal dialog.
window.assemblyRemoval=(()=>{
 let timer;
 function decorate(active,trash){
   const list=$('left').querySelector('[data-fold="assembly"]');
   const item=list.querySelector('[data-act="start"]');
   if(!s.empty){
     const row=document.createElement('div');
     row.className='mountRow';
     item.replaceWith(row);
     row.append(item);
     item.lastElementChild.remove();
     item.querySelector('small').textContent=s.saved?'Enregistré · '+s.limit+'°':'En cours · Non enregistré';
     const label=s.saved?'Retirer le montage':'Écarter la proposition';
     row.insertAdjacentHTML('beforeend',act('remove',s.saved?trash:ic('close',18),'iconbtn',label,active?'disabled':''));
     item.disabled=active;
     if(s.saved){
       item.dataset.act='summary';
       $('right').querySelector('[data-act="remove"]').innerHTML=trash+' Retirer le montage';
     }
   }else{
     item.outerHTML='<div class="emptyMount"><b>Aucun montage sur le couvercle</b><p>La pièce reste dans le modèle.</p>'+
       act('replace',ic('plus',17)+' Ajouter un montage','btn full primary')+'</div>';
     $('right').innerHTML=section('','<h1>Couvercle</h1><p>Le couvercle est posé sur la boîte. Il peut recevoir une nouvelle quincaillerie.</p>')+
       section('Pièce',line('Dimensions','300 × 200 × 17 mm')+line('Mouvement','Aucun')+line('Charnières','0')+line('Perçages liés','0'));
     $('toolbar').querySelector('[data-act="path"]')?.remove();
     $('hint').textContent='Cliquez sur le couvercle pour configurer une nouvelle ouverture.';
   }
   if(!s.empty)$('mountToast')?.remove();
 }
 function clear(){
   const wasSaved=s.saved;
   stop();mark();
   s={...clone(base),empty:true,angle:0,cam:s.cam,grid:s.grid,folds:{...s.folds,assembly:false},extra:s.extra};
   $('modal').close();update(true);
   $('mountToast')?.remove();
   $('vp').insertAdjacentHTML('beforeend','<div id="mountToast" role="status">'+ic('check')+
     (wasSaved?'Montage retiré':'Proposition écartée')+act('undo',ic('undo',15)+'Annuler','btn')+'</div>');
   clearTimeout(timer);
   timer=setTimeout(()=>$('mountToast')?.remove(),6500);
 }
 function action(id){
   if(picker.picking)return false;
   if(id==='replace'){
     document.querySelector('.addButton').click();return true;
   }
   if(id==='summary'){$('right').scrollTop=0;return true}
   if(id==='remove'){
     if(!s.saved){clear();return true}
     const dialog=$('modal');
     dialog.className='big detach';
     dialog.innerHTML='<div class="modalTop"><h2 class="grow">Retirer le montage du couvercle ?</h2>'+
       act('close',ic('close'),'iconbtn','Fermer')+'</div><div class="modalBody">'+
       '<div class="keep">'+ic('lid',30)+'<div><b>Le couvercle reste en place</b><small>Les pièces en bois et les autres montages sont conservés.</small></div></div>'+
       '<div class="minor">Éléments retirés</div>'+
       line('Mouvement','Ouverture à '+s.limit+'°')+
       line('Charnières',s.n+' × '+metal())+
       (s.drill?line('Perçages liés',s.n*4):'')+
       '</div><footer>'+act('confirmRemoval','Retirer le montage','btn primary')+act('close','Annuler','btn')+'</footer>';
     if(!dialog.open)dialog.showModal();
     dialog.querySelector('footer [data-act="close"]').focus();
     return true;
   }
   if(id==='confirmRemoval'){clear();return true}
   if(id==='reset'){
     mark();s=clone(base);update(true);return true;
   }
   return false;
 }
 return {action,decorate};
})();
