-- Notes lose their ids when cleaned, so they travel as numbered links: `#tidy-ref-N` where
-- the note was, and a paragraph starting with `#tidy-note-N` at the end holding its text.
local REF, NOTE = '#tidy-ref-', '#tidy-note-'

local function marker(target, number)
  return pandoc.Link({ pandoc.Str(tostring(number)) }, target .. number)
end

local function number_of(inline, prefix)
  if inline and inline.t == 'Link' and inline.target:sub(1, #prefix) == prefix then
    return tonumber(inline.target:sub(#prefix + 1))
  end
end

local function out(doc)
  local notes = pandoc.Blocks({})
  doc = doc:walk({
    Note = function(note)
      local number = #notes + 1
      local blocks = note.content
      if blocks[1] and blocks[1].t == 'Para' then
        blocks[1].content:insert(1, marker(NOTE, number))
        blocks[1].content:insert(2, pandoc.Space())
      else
        blocks:insert(1, pandoc.Para({ marker(NOTE, number) }))
      end
      notes:extend(blocks)
      return marker(REF, number)
    end,
  })
  doc.blocks:extend(notes)
  pandoc.mediabag.write(pandoc.path.directory(PANDOC_STATE.output_file))
  return doc
end

local function back(doc)
  local notes, current, body = {}, nil, pandoc.Blocks({})
  for _, block in ipairs(doc.blocks) do
    local number = block.t == 'Para' and number_of(block.content[1], NOTE)
    if number then
      block.content:remove(1)
      if block.content[1] and block.content[1].t == 'Space' then block.content:remove(1) end
      current = pandoc.Blocks({})
      notes[number] = current
      if #block.content > 0 then current:insert(block) end
    elseif current then
      current:insert(block)
    else
      body:insert(block)
    end
  end
  doc.blocks = body
  return doc:walk({
    Link = function(link)
      local number = number_of(link, REF)
      if number and notes[number] then return pandoc.Note(notes[number]) end
    end,
  })
end

function Pandoc(doc)
  if FORMAT == 'html' then return out(doc) end
  return back(doc)
end
