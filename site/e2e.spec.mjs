import {test,expect} from '@playwright/test';
test('metadata search and local recipe image preview',async({page})=>{
 await page.goto('http://127.0.0.1:8080/');
 await expect(page.locator('#count')).toContainText('1334');
 await page.locator('#query').fill('暖调负片');
 await expect(page.locator('#cards')).toContainText('暖调负片');
 await expect(page.locator('#count')).toContainText('匹配 1 /');
 const png=Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=','base64');
 // Generate a valid test image using browser canvas, avoiding external assets.
 const bytes=await page.evaluate(()=>{const c=document.createElement('canvas');c.width=4;c.height=4;const ctx=c.getContext('2d');ctx.fillStyle='#806040';ctx.fillRect(0,0,4,4);return Array.from(atob(c.toDataURL('image/png').split(',')[1]),x=>x.charCodeAt(0))});
 await page.locator('#photo').setInputFiles({name:'test.png',mimeType:'image/png',buffer:Buffer.from(bytes)});
 await expect(page.locator('#previewStatus')).toContainText('已加载照片');
 await page.locator('#recipe').selectOption('japanese-fresh-v2');
 await expect(page.locator('#previewStatus')).toContainText('33³ LUT');
 const pixel=async id=>page.locator(id).evaluate(c=>Array.from(c.getContext('2d').getImageData(0,0,1,1).data));
 const before=await pixel('#before');await expect.poll(()=>pixel('#after')).not.toEqual(before);
 await page.locator('#strength').fill('0');await expect.poll(()=>pixel('#after')).toEqual(before);
});
