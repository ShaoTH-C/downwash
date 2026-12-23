// an XFLR5 plane file dropped on the window: units, a section from the library, the aircraft selected
const XML = `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE explane>
<explane version="1.0">
  <Units><length_unit_to_meter>0.0254</length_unit_to_meter><mass_unit_to_kg>0.001</mass_unit_to_kg></Units>
  <Plane>
    <Name>Twin &amp; fin</Name>
    <Inertia><Point_Mass><Tag>Motor</Tag><Mass>230</Mass><coordinates> -10, 0, 1</coordinates></Point_Mass></Inertia>
    <wing>
      <Name>Main</Name><Type>MAINWING</Type><Position>0, 0, 0</Position><Tilt_angle>1.5</Tilt_angle><Symetric>True</Symetric>
      <Sections>
        <Section><y_position>0</y_position><Chord>10</Chord><Right_Side_FoilName>ag13</Right_Side_FoilName><Left_Side_FoilName>ag13</Left_Side_FoilName></Section>
        <Section><y_position>50</y_position><Chord>5</Chord><xOffset>2</xOffset><Right_Side_FoilName>NACA 2412</Right_Side_FoilName><Left_Side_FoilName>NACA 2412</Left_Side_FoilName></Section>
      </Sections>
    </wing>
    <wing>
      <Name>Fin</Name><Type>FIN</Type><Position>30, 5, 0</Position><isFin>true</isFin><isDoubleFin>true</isDoubleFin><Symetric>true</Symetric>
      <Sections>
        <Section><y_position>0</y_position><Chord>6</Chord><Right_Side_FoilName>NACA 0009</Right_Side_FoilName><Left_Side_FoilName>NACA 0009</Left_Side_FoilName></Section>
        <Section><y_position>8</y_position><Chord>4</Chord><Right_Side_FoilName>NACA 0009</Right_Side_FoilName><Left_Side_FoilName>NACA 0009</Left_Side_FoilName></Section>
      </Sections>
    </wing>
  </Plane>
</explane>`;

export default async function (page) {
  const names = () => page.eval(`[...document.querySelectorAll('.tree-row .name')].map((e) => e.textContent).join('|')`);
  await page.open({ theme: 'light', lang: 'en', w: 1530, h: 943, clear: true });
  await page.until(`document.querySelector('canvas')?.dataset.rev > 0`, 15000);
  await page.drop('twin.xml', XML);
  await page.until(`[...document.querySelectorAll('.tree-row .name')].some((e) => e.textContent === 'Twin & fin')`, 15000);
  await page.wait(1500);
  await page.idle(20000);
  const out = { names: await names(), selected: await page.eval(`document.querySelector('.tree-row.on .name')?.textContent`), status: await page.eval(`document.querySelector('.status').textContent`) };
  await page.shot('xflr5');
  await page.key('z', { ctrl: true });
  out.afterUndo = (await names()).includes('Twin & fin');
  if (out.selected !== 'Twin & fin' || out.afterUndo || !/ag13/i.test(out.names)) throw new Error(JSON.stringify(out, null, 1));
  return out;
}
