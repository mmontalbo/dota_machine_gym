local Logger = {}

local function format_message(subsystem, message)
    return string.format("[D2MG][%s] %s", subsystem, message)
end

function Logger.info(subsystem, message)
    print(format_message(subsystem, message))
end

function Logger.warn(subsystem, message)
    print(format_message(subsystem, "WARN: " .. message))
end

function Logger.error(subsystem, message)
    print(format_message(subsystem, "ERROR: " .. message))
end

function Logger.format(subsystem, message)
    return format_message(subsystem, message)
end

return Logger
