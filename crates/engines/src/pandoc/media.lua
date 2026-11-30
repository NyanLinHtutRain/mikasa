-- Pandoc runs sandboxed, so local images are loaded here; links with a scheme are never fetched.
-- Markdown cannot embed files, so its images become data URIs.
local folder = pandoc.path.directory(PANDOC_STATE.input_files[1])
local inline = FORMAT == 'gfm' or FORMAT == 'commonmark'

local function unescape(path)
  return (path:gsub('%%(%x%x)', function(hex) return string.char(tonumber(hex, 16)) end))
end

local function load(src)
  local file = io.open(pandoc.path.join({ folder, unescape(src) }), 'rb')
  if not file then return false end
  pandoc.mediabag.insert(src, nil, file:read('a'))
  file:close()
  return true
end

function Image(image)
  if image.src:match('^%a[%w+.-]+:') then return nil end
  if not pandoc.mediabag.lookup(image.src) and not load(image.src) then return nil end
  if inline then
    image.src = pandoc.mediabag.make_data_uri(pandoc.mediabag.lookup(image.src))
    return image
  end
end
