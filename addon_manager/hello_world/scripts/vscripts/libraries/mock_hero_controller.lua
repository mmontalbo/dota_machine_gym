-- mocks/mock_hero_controller.lua
local MockHeroController = {}

function MockHeroController.QueueCommand(command)
    -- Do nothing for command queuing in the mock
end

function MockHeroController.GetHero(playerID)
    return nil  -- Return no hero for simplicity
end

function MockHeroController.GetHeroState(hero)
    return {}  -- Return empty state for simplicity
end

return MockHeroController
