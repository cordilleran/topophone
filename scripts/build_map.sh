#!/bin/bash
# Snow Course basemap with RustGIS v0.8.0 (host binary, reviewed 11-28). $1 = map dir, $2 = out prefix, $3 = dpi
set -euo pipefail
M=$1; O=$2; DPI=${3:-200}
rustgis-cli run --no-plugins \
  --cmd 'map.projection={"type":"EPSG:3005"}' \
  --cmd 'map.basemap={"name":"blank","color":"#0c1822"}' \
  --cmd "layer.addData={\"path\":\"$M/dem.tif\",\"name\":\"dem\"}" \
  --cmd 'raster.function={"layer":"dem","function":"hillshade","azimuth":315,"altitude":40,"zFactor":1.5,"name":"relief"}' \
  --cmd 'layer.visibility={"layer":"dem","visible":false}' \
  --cmd 'layer.transparency={"layer":"relief","value":88}' \
  --cmd 'layer.blend={"layer":"relief","mode":"screen"}' \
  --cmd "layer.addData={\"path\":\"$M/map.gpkg\",\"layer\":\"streams\",\"name\":\"streams\"}" \
  --cmd 'layer.symbology={"layer":"streams","type":"single"}' \
  --cmd 'layer.lineStrokes={"layer":"streams","strokes":[{"color":"#5f8fab","width":0.4,"cap":"round"}]}' \
  --cmd 'layer.symbolBy={"layer":"streams","strokeWidth":"0.15 + 0.22 * (\"order\" - 3)"}' \
  --cmd "layer.addData={\"path\":\"$M/map.gpkg\",\"layer\":\"extent\",\"name\":\"extent\"}" \
  --cmd 'layer.visibility={"layer":"extent","visible":false}' \
  --cmd "layer.addData={\"path\":\"$M/stations.geojson\",\"name\":\"stations\"}" \
  ${PROBE:+--cmd 'layer.symbology={"layer":"stations","type":"single"}'} \
  --cmd 'layout.new={"name":"snow","page":{"w":160,"h":200},"orientation":"portrait","template":"blank"}' \
  --cmd 'layout.addFrame={"x":0,"y":0,"w":160,"h":200}' \
  --cmd 'layout.frameZoom={"to":"layer","layer":"extent"}' \
  --cmd 'layout.update={"element":1,"border":{"width":0}}' \
  ${PROBE:+--cmd 'layer.visibility={"layer":"stations","visible":true}'} \
  ${NOSTATIONS:+--cmd 'layer.visibility={"layer":"stations","visible":false}'} \
  --cmd 'layout.export={"path":"'"$O"'.png","dpi":'"$DPI"'}' \
  --cmd 'layout.export={"path":"'"$O"'.svg","dpi":'"$DPI"'}' --save "$O.rgis"
