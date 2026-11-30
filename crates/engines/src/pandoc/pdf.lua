-- MuPDF tags all text of 12 pt and up as headings, so levels are set again from the body text size.
local bullets = { ['•'] = true, ['◦'] = true, ['▪'] = true, ['-'] = true, ['–'] = true }
local PARAGRAPH = 4

local function level(block)
  if block.t == 'Header' then return block.level end
  if block.t == 'Para' or block.t == 'Plain' then return PARAGRAPH end
end

local function body_level(blocks)
  local sizes = {}
  for _, block in ipairs(blocks) do
    local at = level(block)
    if at then sizes[at] = (sizes[at] or 0) + #pandoc.utils.stringify(block) end
  end
  local body, most = PARAGRAPH, -1
  for at = PARAGRAPH, 1, -1 do
    if (sizes[at] or 0) > most then body, most = at, sizes[at] or 0 end
  end
  return body
end

local function relevel(blocks)
  local body, rank, next = body_level(blocks), {}, 1
  for at = 1, body - 1 do
    for _, block in ipairs(blocks) do
      if block.t == 'Header' and block.level == at and not rank[at] then rank[at], next = next, next + 1 end
    end
  end
  return blocks:map(function(block)
    if block.t ~= 'Header' then return block end
    if not rank[block.level] then return pandoc.Para(block.content) end
    local plain = block.content:walk { Strong = function(strong) return strong.content end }
    return pandoc.Header(rank[block.level], plain)
  end)
end

local function trimmed(inlines)
  while #inlines > 0 and inlines[#inlines].t == 'Space' do inlines:remove() end
  return inlines
end

-- MuPDF joins the lines of a list into one paragraph, so it is split at each bullet.
local function items(block)
  local first = block.t == 'Para' and block.content[1]
  if not first or first.t ~= 'Str' or not bullets[first.text] then return nil end
  local found = {}
  for _, inline in ipairs(block.content) do
    if inline.t == 'Str' and bullets[inline.text] then
      table.insert(found, pandoc.Inlines {})
    elseif #found[#found] > 0 or inline.t ~= 'Space' then
      found[#found]:insert(inline)
    end
  end
  return found
end

local function lists(blocks)
  local result, pending = pandoc.Blocks {}, {}
  local function flush()
    if #pending > 0 then result:insert(pandoc.BulletList(pending)) end
    pending = {}
  end
  for _, block in ipairs(blocks) do
    local found = items(block)
    if found then
      for _, item in ipairs(found) do table.insert(pending, { pandoc.Plain(trimmed(item)) }) end
    else
      flush()
      result:insert(block)
    end
  end
  flush()
  return result
end

return {
  {
    Div = function(div) return div.content end,
    Image = function(image)
      image.src = image.src:gsub('%%0[AD]', '')
      image.attr = pandoc.Attr()
      return image
    end,
  },
  {
    Pandoc = function(doc)
      doc.blocks = lists(relevel(doc.blocks))
      return doc
    end,
  },
}
