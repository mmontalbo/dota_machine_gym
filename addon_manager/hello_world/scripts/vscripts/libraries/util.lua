-- Utility functions for Hello World addon

function PrintTable(t, indent)
    if type(t) ~= "table" then return end
    indent = indent or 0
    
    for k, v in pairs(t) do
        local spacing = string.rep("  ", indent)
        if type(v) == "table" then
            print(spacing .. k .. ":")
            PrintTable(v, indent + 1)
        else
            print(spacing .. k .. ": " .. tostring(v))
        end
    end
end

function DeepCopy(orig)
    local orig_type = type(orig)
    local copy
    if orig_type == 'table' then
        copy = {}
        for orig_key, orig_value in next, orig, nil do
            copy[DeepCopy(orig_key)] = DeepCopy(orig_value)
        end
        setmetatable(copy, DeepCopy(getmetatable(orig)))
    else
        copy = orig
    end
    return copy
end